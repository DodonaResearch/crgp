use std::collections::BTreeMap;

use diffy::{DiffOptions, Line, Patch};

use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

impl FileChange {
    pub fn is_create(&self) -> bool {
        self.before.is_none()
    }

    pub fn is_delete(&self) -> bool {
        self.after.is_none()
    }
}

pub fn changes_between(
    current: &BTreeMap<String, String>,
    desired: &BTreeMap<String, String>,
) -> Vec<FileChange> {
    let mut paths: Vec<&String> = current.keys().chain(desired.keys()).collect();
    paths.sort();
    paths.dedup();
    paths
        .into_iter()
        .filter_map(|p| {
            let before = current.get(p);
            let after = desired.get(p);
            (before != after).then(|| FileChange {
                path: p.clone(),
                before: before.cloned(),
                after: after.cloned(),
            })
        })
        .collect()
}

pub fn make_patch(changes: &[FileChange]) -> Result<String> {
    let mut out = String::new();
    for change in changes {
        let before = change.before.as_deref().unwrap_or("");
        let after = change.after.as_deref().unwrap_or("");
        if change.is_create() && after.is_empty() {
            return Err(Error::Patch(format!(
                "{}: an empty new file cannot be expressed as a unified diff",
                change.path
            )));
        }
        if change.is_delete() && before.is_empty() {
            return Err(Error::Patch(format!(
                "{}: removing an empty file cannot be expressed as a unified diff",
                change.path
            )));
        }
        let original = if change.is_create() {
            "/dev/null".to_string()
        } else {
            format!("a/{}", change.path)
        };
        let modified = if change.is_delete() {
            "/dev/null".to_string()
        } else {
            format!("b/{}", change.path)
        };
        let work = (before.lines().count() as u64).saturating_mul(after.lines().count() as u64);
        if work > DIFF_WORK_LIMIT {
            out.push_str(&whole_file_patch(&original, &modified, before, after));
            continue;
        }
        let mut options = DiffOptions::new();
        options
            .set_original_filename(original)
            .set_modified_filename(modified);
        let patch = options.create_patch(before, after);
        out.push_str(&patch.to_string());
    }
    Ok(out)
}

pub const DIFF_WORK_LIMIT: u64 = 4_000_000;

fn hunk_lines(out: &mut String, sign: char, text: &str) {
    for line in text.split_inclusive('\n') {
        out.push(sign);
        out.push_str(line);
        if !line.ends_with('\n') {
            out.push_str("\n\\ No newline at end of file\n");
        }
    }
}

pub fn whole_file_patch(original: &str, modified: &str, before: &str, after: &str) -> String {
    let old = before.split_inclusive('\n').count();
    let new = after.split_inclusive('\n').count();
    let start = |n: usize| if n == 0 { 0 } else { 1 };
    let mut out = format!(
        "--- {original}\n+++ {modified}\n@@ -{},{old} +{},{new} @@\n",
        start(old),
        start(new)
    );
    hunk_lines(&mut out, '-', before);
    hunk_lines(&mut out, '+', after);
    out
}

fn strip_side(path: &str) -> String {
    path.strip_prefix("a/")
        .or_else(|| path.strip_prefix("b/"))
        .unwrap_or(path)
        .to_string()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LineCounts {
    pub added: u64,
    pub removed: u64,
}

struct FilePart<'a> {
    original: String,
    modified: String,
    text: &'a str,
}

fn hunk_counts(header: &str) -> Result<(usize, usize)> {
    let bad = || Error::Patch(format!("malformed hunk header {header:?}"));
    let inner = header
        .strip_prefix("@@ ")
        .and_then(|h| h.split(" @@").next())
        .ok_or_else(bad)?;
    let mut fields = inner.split_whitespace();
    let count = |field: Option<&str>, sign: char| -> Result<usize> {
        let field = field.and_then(|f| f.strip_prefix(sign)).ok_or_else(bad)?;
        match field.split_once(',') {
            Some((_, n)) => n.parse().map_err(|_| bad()),
            None => Ok(1),
        }
    };
    let old = count(fields.next(), '-')?;
    let new = count(fields.next(), '+')?;
    Ok((old, new))
}

fn split_patch(patch: &str) -> Result<Vec<FilePart<'_>>> {
    let mut lines: Vec<(usize, &str)> = Vec::new();
    let mut offset = 0;
    for line in patch.split_inclusive('\n') {
        lines.push((offset, line));
        offset += line.len();
    }
    let body = |line: &str| line.trim_end_matches('\n').to_string();
    let mut parts = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let (start, line) = lines[i];
        if line.trim().is_empty() {
            i += 1;
            continue;
        }
        let original = line.strip_prefix("--- ").map(body).ok_or_else(|| {
            Error::Patch(format!("expected a file header, found {:?}", body(line)))
        })?;
        let modified = lines
            .get(i + 1)
            .and_then(|(_, l)| l.strip_prefix("+++ "))
            .map(body)
            .ok_or_else(|| Error::Patch(format!("{original}: missing the +++ header")))?;
        i += 2;
        while let Some((_, header)) = lines.get(i).filter(|(_, l)| l.starts_with("@@")) {
            let (mut old, mut new) = hunk_counts(header.trim_end_matches('\n'))?;
            i += 1;
            while old > 0 || new > 0 {
                let (_, line) = lines.get(i).ok_or_else(|| {
                    Error::Patch(format!("{original}: the patch ends inside a hunk"))
                })?;
                match line.chars().next() {
                    Some(' ' | '\n') if old > 0 && new > 0 => {
                        old -= 1;
                        new -= 1;
                    }
                    Some('-') if old > 0 => old -= 1,
                    Some('+') if new > 0 => new -= 1,
                    Some('\\') => {}
                    _ => {
                        return Err(Error::Patch(format!(
                            "{original}: unexpected line {:?} inside a hunk",
                            body(line)
                        )));
                    }
                }
                i += 1;
            }
            if lines.get(i).is_some_and(|(_, l)| l.starts_with('\\')) {
                i += 1;
            }
        }
        let end = lines.get(i).map(|(o, _)| *o).unwrap_or(patch.len());
        parts.push(FilePart {
            original,
            modified,
            text: &patch[start..end],
        });
    }
    Ok(parts)
}

fn parse_part<'a>(part: &FilePart<'a>) -> Result<Patch<'a, str>> {
    Patch::from_str(part.text).map_err(|e| Error::Patch(format!("{}: {e}", part.modified)))
}

pub fn count_lines(patch: &str) -> Result<LineCounts> {
    let mut counts = LineCounts::default();
    for part in split_patch(patch)? {
        for hunk in parse_part(&part)?.hunks() {
            for line in hunk.lines() {
                match line {
                    Line::Insert(_) => counts.added += 1,
                    Line::Delete(_) => counts.removed += 1,
                    Line::Context(_) => {}
                }
            }
        }
    }
    Ok(counts)
}

fn part_path(part: &FilePart<'_>) -> Result<String> {
    match (part.original.as_str(), part.modified.as_str()) {
        ("/dev/null", "/dev/null") => Err(Error::Patch("a file header names no file".into())),
        ("/dev/null", m) => Ok(strip_side(m)),
        (o, "/dev/null") => Ok(strip_side(o)),
        (o, m) => {
            let path = strip_side(m);
            if strip_side(o) != path {
                return Err(Error::Patch(format!("{path}: renames are not supported")));
            }
            Ok(path)
        }
    }
}

pub fn touched_paths(patch: &str) -> Result<Vec<String>> {
    split_patch(patch)?.iter().map(part_path).collect()
}

pub fn apply_patch<F>(patch: &str, mut read: F) -> Result<Vec<FileChange>>
where
    F: FnMut(&str) -> Option<String>,
{
    let mut changes: Vec<FileChange> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for part in split_patch(patch)? {
        let path = part_path(&part)?;
        let text = parse_part(&part)?;
        let change = if part.original == "/dev/null" {
            if read(&path).is_some() {
                return Err(Error::Conflict(format!("{path}: already exists")));
            }
            let after =
                diffy::apply("", &text).map_err(|e| Error::Conflict(format!("{path}: {e}")))?;
            FileChange {
                path,
                before: None,
                after: Some(after),
            }
        } else {
            let before =
                read(&path).ok_or_else(|| Error::Conflict(format!("{path}: does not exist")))?;
            let after = diffy::apply(&before, &text)
                .map_err(|e| Error::Conflict(format!("{path}: {e}")))?;
            if part.modified == "/dev/null" {
                if !after.is_empty() {
                    return Err(Error::Conflict(format!(
                        "{path}: the file has changed since the patch was made"
                    )));
                }
                FileChange {
                    path,
                    before: Some(before),
                    after: None,
                }
            } else {
                FileChange {
                    path,
                    before: Some(before),
                    after: Some(after),
                }
            }
        };
        if !seen.insert(change.path.clone()) {
            return Err(Error::Patch(format!(
                "{}: touched twice in one patch",
                change.path
            )));
        }
        changes.push(change);
    }
    if changes.is_empty() {
        return Err(Error::Patch("the patch changes no files".into()));
    }
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
        entries
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn round_trip(current: &BTreeMap<String, String>, desired: &BTreeMap<String, String>) {
        let changes = changes_between(current, desired);
        let patch = make_patch(&changes).unwrap();
        let applied = apply_patch(&patch, |p| current.get(p).cloned()).unwrap();
        let mut result = current.clone();
        for c in applied {
            match c.after {
                Some(text) => {
                    result.insert(c.path, text);
                }
                None => {
                    result.remove(&c.path);
                }
            }
        }
        assert_eq!(&result, desired);
    }

    #[test]
    fn round_trips_modify_create_and_delete() {
        let current = map(&[
            ("a.md", "one\ntwo\nthree\n"),
            ("b.md", "keep\n"),
            ("c.md", "gone\nsoon\n"),
        ]);
        let desired = map(&[
            ("a.md", "one\n2\nthree\nfour\n"),
            ("b.md", "keep\n"),
            ("d/new.md", "fresh\n"),
        ]);
        round_trip(&current, &desired);
    }

    #[test]
    fn round_trips_missing_final_newline() {
        let current = map(&[("a.md", "one\ntwo")]);
        let desired = map(&[("a.md", "one\ntwo\nthree")]);
        round_trip(&current, &desired);
    }

    #[test]
    fn round_trips_lines_that_look_like_headers() {
        let current = map(&[("a.md", "-- x\n++ y\n--- z\n")]);
        let desired = map(&[("a.md", "+++ y\n--- z\n-- w\n")]);
        round_trip(&current, &desired);
    }

    #[test]
    fn labels_files_and_counts_lines() {
        let current = map(&[("a.md", "one\n")]);
        let desired = map(&[("a.md", "uno\n"), ("n.md", "x\ny\n")]);
        let patch = make_patch(&changes_between(&current, &desired)).unwrap();
        assert!(patch.contains("--- a/a.md\n+++ b/a.md\n"));
        assert!(patch.contains("--- /dev/null\n+++ b/n.md\n"));
        assert_eq!(
            count_lines(&patch).unwrap(),
            LineCounts {
                added: 3,
                removed: 1
            }
        );
        assert_eq!(touched_paths(&patch).unwrap(), vec!["a.md", "n.md"]);
    }

    #[test]
    fn refuses_a_patch_that_no_longer_applies() {
        let current = map(&[("a.md", "one\ntwo\nthree\n")]);
        let desired = map(&[("a.md", "one\n2\nthree\n")]);
        let patch = make_patch(&changes_between(&current, &desired)).unwrap();
        let moved = map(&[("a.md", "uno\ndos\ntres\n")]);
        assert!(apply_patch(&patch, |p| moved.get(p).cloned()).is_err());
        assert!(apply_patch(&patch, |_| None).is_err());
    }

    #[test]
    fn pathological_diffs_fall_back_to_a_whole_file_hunk_that_applies() {
        let before: String = (0..30_000).map(|n| format!("a{n}\n")).collect();
        let after: String = (0..30_000).map(|n| format!("b{n}\n")).collect();
        let current = map(&[("big.md", &before)]);
        let desired = map(&[("big.md", &after)]);
        let started = std::time::Instant::now();
        round_trip(&current, &desired);
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
        let patch = make_patch(&changes_between(&current, &desired)).unwrap();
        assert!(patch.contains("@@ -1,30000 +1,30000 @@"));
        let no_newline = map(&[("x.md", &"x\n".repeat(3000))]);
        let changed = map(&[("x.md", &format!("{}end", "y\n".repeat(3000)))]);
        round_trip(&no_newline, &changed);
    }

    #[test]
    fn a_first_file_without_a_final_newline_round_trips() {
        let current = map(&[("a.md", "one\ntwo"), ("b.md", "x\n")]);
        let desired = map(&[("a.md", "one\nthree"), ("b.md", "y\n")]);
        round_trip(&current, &desired);
        let current = map(&[("a.md", "one\ntwo\n"), ("b.md", "x")]);
        let desired = map(&[("a.md", "one\ntwo"), ("b.md", "x\nz")]);
        round_trip(&current, &desired);
        let big_before: String = (0..3000).map(|n| format!("a{n}\n")).collect();
        let big_after: String = (0..3000).map(|n| format!("b{n}\n")).collect::<String>() + "end";
        let current = map(&[("a.md", &big_before), ("b.md", "x\n")]);
        let desired = map(&[("a.md", &big_after), ("b.md", "y\n")]);
        round_trip(&current, &desired);
    }

    #[test]
    fn refuses_empty_new_files() {
        let changes = vec![FileChange {
            path: "e.md".into(),
            before: None,
            after: Some(String::new()),
        }];
        assert!(make_patch(&changes).is_err());
    }
}
