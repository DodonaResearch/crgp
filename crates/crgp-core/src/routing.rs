use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::config::Context;
use crate::model::rel_string;

static LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([^\]]*)\]\(([^)\s]+)\)").expect("link pattern"));
static PLAIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Za-z0-9_][A-Za-z0-9_./-]*\.md$").expect("plain path pattern")
});

fn plain_paths(cell: &str) -> Vec<&str> {
    cell.split(|c: char| c.is_whitespace() || matches!(c, '`' | ',' | '(' | ')' | ';' | ':'))
        .map(|t| t.trim_end_matches('.'))
        .filter(|t| PLAIN.is_match(t))
        .collect()
}

static SCHEME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z]+:").expect("scheme"));
static SEPARATOR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*:?-+:?\s*$").expect("separator cell"));

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub task: String,
    pub files: Vec<String>,
}

impl Row {
    pub fn label(&self) -> String {
        self.files.join(" + ")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Routing {
    pub rows: Vec<Row>,
}

impl Routing {
    pub fn has_table(&self) -> bool {
        !self.rows.is_empty()
    }

    pub fn routes(&self, rel: &str) -> bool {
        self.rows.iter().any(|r| r.files.iter().any(|f| f == rel))
    }

    pub fn row_for(&self, rel: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.files.iter().any(|f| f == rel))
    }
}

fn cells(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    let inner = trimmed.strip_prefix('|').unwrap_or(trimmed);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    inner.split('|').map(|c| c.trim().to_string()).collect()
}

fn is_separator(line: &str) -> bool {
    let cs = cells(line);
    !cs.is_empty() && cs.iter().all(|c| SEPARATOR.is_match(c))
}

pub fn lexical(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn resolve(index_dir: &str, target: &str) -> Option<String> {
    let path = target.split('#').next().unwrap_or("");
    if path.is_empty() || SCHEME.is_match(path) || path.starts_with('~') || path.starts_with('/') {
        return None;
    }
    if index_dir.is_empty() {
        lexical(path)
    } else {
        lexical(&format!("{index_dir}/{path}"))
    }
}

pub fn parse(ctx: &Context, index: &str, is_file: &dyn Fn(&str) -> bool) -> Routing {
    let index_dir = Path::new(ctx.index())
        .parent()
        .map(rel_string)
        .unwrap_or_default();
    let lines: Vec<&str> = index.lines().collect();
    let mut rows = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if !lines[i].starts_with('|') {
            i += 1;
            continue;
        }
        let start = i;
        while i < lines.len() && lines[i].starts_with('|') {
            i += 1;
        }
        let block = &lines[start..i];
        if block.len() < 2 || !is_separator(block[1]) || cells(block[0]).len() < 2 {
            continue;
        }
        let mut table_rows = Vec::new();
        for line in &block[2..] {
            let cs = cells(line);
            let mut files: Vec<String> = Vec::new();
            let mut add = |rel: Option<String>| {
                if let Some(rel) = rel
                    && rel != ctx.index()
                    && is_file(&rel)
                    && !files.contains(&rel)
                {
                    files.push(rel);
                }
            };
            for (n, cell) in cs.iter().enumerate() {
                for cap in LINK.captures_iter(cell) {
                    add(resolve(&index_dir, &cap[2]));
                }
                if n > 0 {
                    let stripped = LINK.replace_all(cell, " ");
                    for path in plain_paths(&stripped) {
                        add(resolve(&index_dir, path));
                    }
                }
            }
            table_rows.push(Row {
                task: cs.first().cloned().unwrap_or_default(),
                files,
            });
        }
        if table_rows.iter().any(|r| !r.files.is_empty()) {
            rows.extend(table_rows.into_iter().filter(|r| !r.files.is_empty()));
        }
    }
    Routing { rows }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn ctx() -> Context {
        Context::with_config("/tmp/x", Config::default()).unwrap()
    }

    fn files(list: &[&str]) -> impl Fn(&str) -> bool {
        let owned: Vec<String> = list.iter().map(|s| s.to_string()).collect();
        move |rel: &str| owned.iter().any(|f| f == rel)
    }

    #[test]
    fn reads_links_and_plain_paths() {
        let index = "# Index\n\n| If your task involves | Open |\n|---|---|\n| Deploying | [ops/deploy.md](ops/deploy.md) |\n| Servers | ops/servers.md |\n| Secrets | `ops/secrets.md`, then ops/servers.md |\n";
        let r = parse(
            &ctx(),
            index,
            &files(&["ops/deploy.md", "ops/servers.md", "ops/secrets.md"]),
        );
        assert_eq!(r.rows.len(), 3);
        assert_eq!(r.rows[0].files, vec!["ops/deploy.md"]);
        assert_eq!(r.rows[1].files, vec!["ops/servers.md"]);
        assert_eq!(r.rows[2].files, vec!["ops/secrets.md", "ops/servers.md"]);
        assert_eq!(r.rows[2].label(), "ops/secrets.md + ops/servers.md");
        assert_eq!(r.rows[2].task, "Secrets");
        assert!(r.routes("ops/servers.md"));
    }

    #[test]
    fn every_plain_path_in_a_cell_is_found() {
        let all = files(&["ops/a.md", "ops/b.md", "ops/c.md"]);
        for cell in [
            "ops/a.md ops/b.md ops/c.md",
            "ops/a.md,ops/b.md,ops/c.md",
            "ops/a.md, then ops/b.md; ops/c.md.",
            "`ops/a.md`,`ops/b.md` (ops/c.md)",
        ] {
            let index = format!("| Task | Open |\n|---|---|\n| X | {cell} |\n");
            let r = parse(&ctx(), &index, &all);
            assert_eq!(
                r.rows[0].files,
                vec!["ops/a.md", "ops/b.md", "ops/c.md"],
                "{cell}"
            );
        }
    }

    #[test]
    fn requires_a_real_table() {
        let no_separator = "| a | [ops/a.md](ops/a.md) |\n| b | c |\n";
        assert!(!parse(&ctx(), no_separator, &files(&["ops/a.md"])).has_table());
        let prose = "See [ops/a.md](ops/a.md).\n";
        assert!(!parse(&ctx(), prose, &files(&["ops/a.md"])).has_table());
        let unrelated = "| Name | Value |\n|---|---|\n| x | y |\n";
        assert!(!parse(&ctx(), unrelated, &files(&["ops/a.md"])).has_table());
    }

    #[test]
    fn resolves_paths_lexically() {
        assert_eq!(lexical("ops/../ops/a.md").as_deref(), Some("ops/a.md"));
        assert_eq!(lexical("../a.md"), None);
        assert_eq!(lexical("./a.md").as_deref(), Some("a.md"));
    }

    #[test]
    fn ignores_files_that_are_not_context_files() {
        let index = "| Task | Open |\n|---|---|\n| A | [x](https://example.org/a.md) ops/missing.md [b](ops/b.md) |\n";
        let r = parse(&ctx(), index, &files(&["ops/b.md"]));
        assert_eq!(r.rows[0].files, vec!["ops/b.md"]);
    }
}
