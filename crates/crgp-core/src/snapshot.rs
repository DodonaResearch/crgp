use std::collections::BTreeMap;
use std::path::Path;

use crate::config::Context;
use crate::error::{Error, Result};
use crate::fsx::{self, Dir, EntryKind, ReadError};
use crate::model::Kind;
use crate::patch::FileChange;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapEntry {
    pub rel: String,
    pub content: std::result::Result<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lookup<'a> {
    Missing,
    Unreadable(&'a str),
    Text(&'a str),
}

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub entries: Vec<SnapEntry>,
    pub missing: Vec<String>,
    pub file_count: usize,
    pub byte_count: u64,
    pub root_conflicts: Vec<String>,
}

fn over_budget(ctx: &Context) -> Error {
    let budget = ctx.config.limits.max_context_bytes;
    Error::Refused(format!(
        "the context holds more than {budget} bytes (limits.max_context_bytes); raise the limit or split the context"
    ))
}

fn decode(bytes: Vec<u8>) -> std::result::Result<String, String> {
    String::from_utf8(bytes).map_err(|_| "is not valid UTF-8".to_string())
}

fn problem(e: ReadError) -> String {
    e.to_string()
}

pub fn open_root(ctx: &Context) -> Result<Dir> {
    ctx.root_handle().map_err(|e| Error::Io {
        path: ctx.root.clone(),
        source: e,
    })
}

pub fn state_id(ctx: &Context, root: &Dir) -> Option<(u64, u64)> {
    let dir = match ctx.state_rel() {
        Some(rel) if !rel.is_empty() => root.sub_path(&rel, false).ok()?,
        _ => ctx.external_state(false).ok()??,
    };
    dir.id().ok()
}

struct Walker<'a> {
    ctx: &'a Context,
    state: Option<(u64, u64)>,
    state_rel: Option<String>,
    count: usize,
    bytes: u64,
    entries: Vec<SnapEntry>,
    truncated: bool,
}

impl Walker<'_> {
    fn walk(&mut self, dir: &Dir, rel: &str) -> Result<()> {
        let entries = dir.entries().map_err(|e| Error::Io {
            path: self.ctx.root.join(rel),
            source: e,
        })?;
        for entry in entries {
            if self.truncated {
                return Ok(());
            }
            let child = format!("{rel}/{}", entry.name);
            match entry.kind {
                EntryKind::Dir => {
                    if Some(entry.id) == self.state || self.state_rel.as_deref() == Some(&child) {
                        continue;
                    }
                    match dir.sub(&entry.name) {
                        Ok(sub) => self.walk(&sub, &child)?,
                        Err(e) => self.entries.push(SnapEntry {
                            rel: child,
                            content: Err(e.to_string()),
                        }),
                    }
                }
                EntryKind::File => {
                    self.count += 1;
                    if self.count > self.ctx.config.limits.max_files {
                        self.truncated = true;
                        self.entries.push(SnapEntry {
                            rel: child,
                            content: Err(format!(
                                "the context holds more than {} files; the rest were not read",
                                self.ctx.config.limits.max_files
                            )),
                        });
                        return Ok(());
                    }
                    let read = dir.read_file(&entry.name, self.ctx.config.limits.max_file_bytes);
                    if let Ok(bytes) = &read {
                        self.bytes = self.bytes.saturating_add(bytes.len() as u64);
                        if self.bytes > self.ctx.config.limits.max_context_bytes {
                            return Err(over_budget(self.ctx));
                        }
                    }
                    let content = read.map_err(problem).and_then(decode);
                    self.entries.push(SnapEntry {
                        rel: child,
                        content,
                    });
                }
                EntryKind::Symlink => self.entries.push(SnapEntry {
                    rel: child,
                    content: Err(problem(ReadError::Symlink)),
                }),
                EntryKind::Other => self.entries.push(SnapEntry {
                    rel: child,
                    content: Err(problem(ReadError::NotRegular)),
                }),
            }
        }
        Ok(())
    }
}

impl Snapshot {
    pub fn take(ctx: &Context) -> Result<Snapshot> {
        let root = open_root(ctx)?;
        Snapshot::take_from(ctx, &root)
    }

    pub fn take_at(ctx: &Context, dir: &Path) -> Result<Snapshot> {
        let other = Context::with_config(dir, ctx.config.clone())?;
        Snapshot::take(&other)
    }

    pub fn take_from(ctx: &Context, root: &Dir) -> Result<Snapshot> {
        Snapshot::take_guarded(ctx, root, state_id(ctx, root))
    }

    pub(crate) fn take_guarded(
        ctx: &Context,
        root: &Dir,
        state: Option<fsx::DirId>,
    ) -> Result<Snapshot> {
        if state.is_some() && root.id().ok() == state {
            return Err(Error::Refused(format!(
                "the state folder {} is the context root",
                ctx.state_dir().display()
            )));
        }
        let mut walker = Walker {
            ctx,
            state,
            state_rel: ctx.state_rel().filter(|s| !s.is_empty()),
            count: 0,
            bytes: 0,
            entries: Vec::new(),
            truncated: false,
        };
        for scope in ctx.scope_dirs() {
            let parts: Vec<&str> = scope.split('/').collect();
            match fsx::open_guarded(root, &parts, false, state) {
                Ok(dir) => walker.walk(&dir, scope)?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound || fsx::is_inside_state(&e) => {}
                Err(e) => walker.entries.push(SnapEntry {
                    rel: scope.to_string(),
                    content: Err(e.to_string()),
                }),
            }
        }
        let mut bytes = walker.bytes;
        let root_conflicts: Vec<String> = root
            .entries()
            .map_err(|e| Error::Io {
                path: ctx.root.clone(),
                source: e,
            })?
            .into_iter()
            .map(|e| e.name)
            .filter(|name| name.contains(".conflict-"))
            .collect();
        let mut snap = Snapshot {
            root_conflicts,
            byte_count: 0,
            file_count: walker.count.min(ctx.config.limits.max_files),
            entries: walker.entries,
            missing: Vec::new(),
        };
        for rel in ctx.root_files() {
            if ctx.walked(rel) {
                if !snap.contains(rel) {
                    snap.missing.push(rel.to_string());
                }
                continue;
            }
            match fsx::read_guarded(root, rel, ctx.config.limits.max_file_bytes, state) {
                Ok(read) => {
                    bytes = bytes.saturating_add(read.len() as u64);
                    if bytes > ctx.config.limits.max_context_bytes {
                        return Err(over_budget(ctx));
                    }
                    snap.entries.push(SnapEntry {
                        rel: rel.to_string(),
                        content: decode(read),
                    });
                }
                Err(ReadError::Missing) => snap.missing.push(rel.to_string()),
                Err(e) => snap.entries.push(SnapEntry {
                    rel: rel.to_string(),
                    content: Err(problem(e)),
                }),
            }
        }
        snap.byte_count = bytes;
        Ok(snap)
    }

    pub fn text(&self, rel: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|e| e.rel == rel)
            .and_then(|e| e.content.as_deref().ok())
    }

    pub fn lookup(&self, rel: &str) -> Lookup<'_> {
        match self.entries.iter().find(|e| e.rel == rel) {
            None => Lookup::Missing,
            Some(SnapEntry {
                content: Ok(text), ..
            }) => Lookup::Text(text),
            Some(SnapEntry {
                content: Err(problem),
                ..
            }) => Lookup::Unreadable(problem),
        }
    }

    pub fn contains(&self, rel: &str) -> bool {
        self.entries.iter().any(|e| e.rel == rel)
    }

    pub fn texts(&self) -> BTreeMap<String, String> {
        self.entries
            .iter()
            .filter_map(|e| e.content.as_ref().ok().map(|t| (e.rel.clone(), t.clone())))
            .collect()
    }

    pub fn problems(&self) -> Vec<(&str, &str)> {
        self.entries
            .iter()
            .filter_map(|e| {
                e.content
                    .as_ref()
                    .err()
                    .map(|p| (e.rel.as_str(), p.as_str()))
            })
            .collect()
    }

    pub fn has_dir(&self, rel: &str) -> bool {
        let prefix = format!("{rel}/");
        self.entries.iter().any(|e| e.rel.starts_with(&prefix))
    }

    pub fn files_of(&self, ctx: &Context) -> Vec<(&str, Kind, &str)> {
        self.entries
            .iter()
            .filter_map(|e| {
                let text = e.content.as_deref().ok()?;
                Some((e.rel.as_str(), ctx.kind_of(&e.rel)?, text))
            })
            .collect()
    }

    pub fn with_changes(&self, ctx: &Context, changes: &[FileChange]) -> Snapshot {
        use std::collections::{HashMap, HashSet};
        let root_files = ctx.root_files();
        let by_path: HashMap<&str, &SnapEntry> =
            self.entries.iter().map(|e| (e.rel.as_str(), e)).collect();
        let changed: HashMap<&str, &FileChange> =
            changes.iter().map(|c| (c.path.as_str(), c)).collect();
        let max_bytes = ctx.config.limits.max_file_bytes;
        let content_of = |after: &str| {
            if after.len() as u64 > max_bytes {
                Err(problem(ReadError::TooLarge(max_bytes)))
            } else {
                Ok(after.to_string())
            }
        };
        let mut count = self.file_count;
        let mut bytes = self.byte_count;
        let mut created: HashSet<&str> = HashSet::new();
        for change in changes {
            let previous = by_path.get(change.path.as_str());
            if let Some(Ok(before)) = previous.map(|e| &e.content) {
                bytes = bytes.saturating_sub(before.len() as u64);
            }
            if let Some(after) = &change.after {
                bytes = bytes.saturating_add(after.len() as u64);
            }
            if ctx.walked(&change.path) {
                if change.after.is_some() && previous.is_none() {
                    count += 1;
                    created.insert(change.path.as_str());
                } else if change.after.is_none() && previous.is_some() {
                    count = count.saturating_sub(1);
                }
            }
        }
        let mut scoped: Vec<SnapEntry> = Vec::new();
        let mut roots: Vec<SnapEntry> = Vec::new();
        for e in &self.entries {
            let entry = match changed.get(e.rel.as_str()) {
                Some(change) => match &change.after {
                    Some(after) => SnapEntry {
                        rel: e.rel.clone(),
                        content: content_of(after),
                    },
                    None => continue,
                },
                None => e.clone(),
            };
            if root_files.contains(&entry.rel.as_str()) {
                roots.push(entry);
            } else {
                scoped.push(entry);
            }
        }
        for change in changes {
            if by_path.contains_key(change.path.as_str()) {
                continue;
            }
            if let Some(after) = &change.after {
                let entry = SnapEntry {
                    rel: change.path.clone(),
                    content: content_of(after),
                };
                if root_files.contains(&entry.rel.as_str()) {
                    roots.push(entry);
                } else {
                    scoped.push(entry);
                }
            }
        }
        let mut missing: Vec<String> = self
            .missing
            .iter()
            .filter(|m| !changed.get(m.as_str()).is_some_and(|c| c.after.is_some()))
            .cloned()
            .collect();
        for change in changes {
            if change.after.is_none()
                && root_files.contains(&change.path.as_str())
                && !missing.contains(&change.path)
            {
                missing.push(change.path.clone());
            }
        }
        scoped.sort_by(|a, b| a.rel.split('/').cmp(b.rel.split('/')));
        roots.sort_by_key(|e| root_files.iter().position(|r| *r == e.rel));
        let budget = ctx.config.limits.max_context_bytes;
        if bytes > budget {
            for entry in scoped.iter_mut().chain(roots.iter_mut()).filter(|e| {
                changed
                    .get(e.rel.as_str())
                    .is_some_and(|c| c.after.is_some())
            }) {
                entry.content = Err(format!(
                    "would make the context hold {bytes} bytes, over limits.max_context_bytes ({budget})"
                ));
            }
        }
        let max = ctx.config.limits.max_files;
        if count > max {
            for entry in scoped
                .iter_mut()
                .chain(roots.iter_mut())
                .filter(|e| created.contains(e.rel.as_str()))
            {
                entry.content = Err(format!(
                    "would make the context hold {count} files, over the limit of {max}"
                ));
            }
        }
        scoped.extend(roots);
        Snapshot {
            entries: scoped,
            missing,
            file_count: count,
            byte_count: bytes,
            root_conflicts: self.root_conflicts.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn write(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn fixture() -> (tempfile::TempDir, Context, Dir) {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "OPERATIONS.md", "# Index\n");
        write(dir.path(), "ORCHESTRATE.md", "# Conduct\n");
        write(dir.path(), "ops/a.md", "a\n");
        write(dir.path(), "ops/projects/README.md", "readme\n");
        let ctx = Context::with_config(dir.path(), Config::default()).unwrap();
        let root = Dir::open_root(dir.path()).unwrap();
        (dir, ctx, root)
    }

    #[test]
    fn directories_matching_the_state_identity_are_skipped_under_any_name() {
        let (_dir, ctx, root) = fixture();
        let alias = root.sub_path("ops/projects", false).unwrap().id().unwrap();
        let snap = Snapshot::take_guarded(&ctx, &root, Some(alias)).unwrap();
        assert!(snap.text("ops/a.md").is_some());
        assert!(!snap.contains("ops/projects/README.md"));
        assert!(matches!(
            fsx::read_guarded(&root, "ops/projects/README.md", 100, Some(alias)),
            Err(ReadError::InsideState)
        ));
    }

    #[test]
    fn a_scope_root_matching_the_state_identity_is_never_read() {
        let (_dir, ctx, root) = fixture();
        let alias = root.sub_path("ops", false).unwrap().id().unwrap();
        let snap = Snapshot::take_guarded(&ctx, &root, Some(alias)).unwrap();
        assert!(snap.entries.iter().all(|e| !e.rel.starts_with("ops/")));
        assert!(snap.text("OPERATIONS.md").is_some());
    }

    #[test]
    fn a_root_matching_the_state_identity_is_refused() {
        let (_dir, ctx, root) = fixture();
        let alias = root.id().unwrap();
        assert!(Snapshot::take_guarded(&ctx, &root, Some(alias)).is_err());
    }

    #[test]
    fn patched_content_over_the_limit_is_a_problem_in_the_trial() {
        let (dir, _ctx, root) = fixture();
        let mut config = Config::default();
        config.limits.max_file_bytes = 16;
        let ctx = Context::with_config(dir.path(), config).unwrap();
        let snap = Snapshot::take_from(&ctx, &root).unwrap();
        let change = FileChange {
            path: "ops/a.md".into(),
            before: Some("a\n".into()),
            after: Some("x".repeat(17)),
        };
        let after = snap.with_changes(&ctx, &[change]);
        assert!(
            matches!(after.lookup("ops/a.md"), Lookup::Unreadable(p) if p.contains("16 byte limit"))
        );
    }

    #[test]
    fn a_context_over_the_byte_budget_is_refused() {
        let (dir, _ctx, root) = fixture();
        let mut config = Config::default();
        config.limits.max_context_bytes = 4;
        let ctx = Context::with_config(dir.path(), config).unwrap();
        let err = Snapshot::take_from(&ctx, &root).unwrap_err();
        assert!(err.to_string().contains("max_context_bytes"), "{err}");
    }

    #[test]
    fn hard_linked_files_are_problems() {
        let (dir, ctx, root) = fixture();
        let outside = tempfile::tempdir_in(dir.path()).unwrap();
        std::fs::write(outside.path().join("secret.md"), "secret").unwrap();
        std::fs::hard_link(
            outside.path().join("secret.md"),
            dir.path().join("ops/linked.md"),
        )
        .unwrap();
        let snap = Snapshot::take_from(&ctx, &root).unwrap();
        assert!(
            matches!(snap.lookup("ops/linked.md"), Lookup::Unreadable(p) if p.contains("hard link"))
        );
        assert_eq!(snap.lookup("ops/missing.md"), Lookup::Missing);
        assert_eq!(snap.lookup("ops/a.md"), Lookup::Text("a\n"));
    }
}
