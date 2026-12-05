use serde::Serialize;

use crate::config::Context;
use crate::error::Result;
use crate::frontmatter::{self, Fields};
use crate::snapshot::Snapshot;
use crate::text::split_lines;

#[derive(Debug, Clone, Copy, Default)]
pub struct Scopes {
    pub topics: bool,
    pub projects: bool,
    pub archive: bool,
}

impl Scopes {
    pub fn or_default(self) -> Scopes {
        if self.topics || self.projects || self.archive {
            self
        } else {
            Scopes {
                topics: true,
                projects: true,
                archive: false,
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hit {
    pub path: String,
    pub heading: Option<String>,
}

fn markdown_in<'a>(snap: &'a Snapshot, dir: &str) -> Vec<(&'a str, &'a str)> {
    snap.entries
        .iter()
        .filter(|e| {
            e.rel.ends_with(".md")
                && e.rel
                    .rsplit_once('/')
                    .is_some_and(|(parent, _)| parent == dir)
        })
        .filter_map(|e| e.content.as_deref().ok().map(|t| (e.rel.as_str(), t)))
        .collect()
}

fn haystack(fields: &Fields) -> Vec<&str> {
    let mut hay: Vec<&str> = ["title", "purpose"]
        .iter()
        .filter_map(|k| frontmatter::string(fields, k))
        .collect();
    hay.extend(frontmatter::strings(fields, "routes"));
    hay.extend(frontmatter::strings(fields, "repos"));
    hay
}

pub const MAX_QUERY_BYTES: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SearchResult {
    pub hits: Vec<Hit>,
    pub truncated: bool,
}

pub fn check_query(text: &str) -> Result<()> {
    if text.len() > MAX_QUERY_BYTES {
        return Err(crate::error::Error::Refused(format!(
            "the query is {} bytes, over the {MAX_QUERY_BYTES} byte limit",
            text.len()
        )));
    }
    Ok(())
}

pub fn search(ctx: &Context, text: &str, scopes: Scopes) -> Result<SearchResult> {
    check_query(text)?;
    let max = ctx.config.limits.max_search_results;
    let mut hits = search_bounded(
        &Snapshot::take(ctx)?,
        ctx,
        text,
        scopes,
        max.saturating_add(1),
    );
    let truncated = hits.len() > max;
    hits.truncate(max);
    Ok(SearchResult { hits, truncated })
}

pub fn search_snapshot(snap: &Snapshot, ctx: &Context, text: &str, scopes: Scopes) -> Vec<Hit> {
    search_bounded(snap, ctx, text, scopes, usize::MAX)
}

fn search_bounded(
    snap: &Snapshot,
    ctx: &Context,
    text: &str,
    scopes: Scopes,
    stop_at: usize,
) -> Vec<Hit> {
    let needle = text.to_lowercase();
    let scopes = scopes.or_default();
    let mut files = Vec::new();
    if scopes.topics {
        files.extend(markdown_in(snap, ctx.topics_dir()));
    }
    if scopes.projects {
        files.extend(markdown_in(snap, ctx.projects_dir()));
    }
    if scopes.archive {
        files.extend(markdown_in(snap, ctx.archive_dir()));
    }
    let mut hits = Vec::new();
    for (rel, content) in files {
        if hits.len() >= stop_at {
            break;
        }
        let (fields, body) = frontmatter::parse_lenient(content);
        if haystack(&fields)
            .iter()
            .any(|h| h.to_lowercase().contains(&needle))
        {
            hits.push(Hit {
                path: rel.to_string(),
                heading: None,
            });
            continue;
        }
        for line in split_lines(body) {
            if hits.len() >= stop_at {
                break;
            }
            if line.starts_with('#') && line.to_lowercase().contains(&needle) {
                hits.push(Hit {
                    path: rel.to_string(),
                    heading: Some(line.trim_start_matches('#').trim().to_string()),
                });
            }
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use std::path::Path;

    fn write(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn fixture() -> (tempfile::TempDir, Context) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(
            root,
            "ops/dns.md",
            "---\ntitle: \"Domains and DNS\"\npurpose: \"Registrars.\"\nroutes: [\"Cloudflare\"]\n---\n\n# DNS\n\n## Renewals\n",
        );
        write(
            root,
            "ops/deploy.md",
            "---\ntitle: \"Deploy\"\n---\n\n# Deploy\n\n## DNS cut-over\n\n### dns rollback\n",
        );
        write(
            root,
            "ops/projects/shop.md",
            "---\ntitle: \"Shop\"\nrepos: [\"shop-web\"]\n---\n",
        );
        write(
            root,
            "ops/archive/2026-01-01-dns-move.md",
            "---\ntitle: \"DNS move\"\n---\n",
        );
        let ctx = Context::with_config(root, Config::default()).unwrap();
        (dir, ctx)
    }

    fn paths(hits: &[Hit]) -> Vec<String> {
        hits.iter()
            .map(|h| match &h.heading {
                Some(head) => format!("{}\t{head}", h.path),
                None => h.path.clone(),
            })
            .collect()
    }

    #[test]
    fn frontmatter_matches_win_over_headings() {
        let (_dir, ctx) = fixture();
        let hits = search(&ctx, "DNS", Scopes::default()).unwrap().hits;
        assert_eq!(
            paths(&hits),
            vec![
                "ops/deploy.md\tDNS cut-over",
                "ops/deploy.md\tdns rollback",
                "ops/dns.md"
            ]
        );
    }

    #[test]
    fn routes_and_repos_are_searched_case_insensitively() {
        let (_dir, ctx) = fixture();
        assert_eq!(
            paths(&search(&ctx, "cloudFLARE", Scopes::default()).unwrap().hits),
            vec!["ops/dns.md"]
        );
        assert_eq!(
            paths(&search(&ctx, "shop-web", Scopes::default()).unwrap().hits),
            vec!["ops/projects/shop.md"]
        );
    }

    #[test]
    fn symlinked_files_are_never_searched() {
        let (dir, ctx) = fixture();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(
            outside.path().join("leak.md"),
            "---\ntitle: \"LEAKED\"\n---\n# LEAKED\n",
        )
        .unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("leak.md"),
            dir.path().join("ops/leak.md"),
        )
        .unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("ops/projects/linked")).unwrap();
        assert!(
            search(&ctx, "leaked", Scopes::default())
                .unwrap()
                .hits
                .is_empty()
        );
    }

    #[test]
    fn results_and_queries_are_capped() {
        let (dir, _ctx) = fixture();
        let mut config = Config::default();
        config.limits.max_search_results = 1;
        let ctx = Context::with_config(dir.path(), config).unwrap();
        let result = search(&ctx, "dns", Scopes::default()).unwrap();
        assert_eq!(result.hits.len(), 1);
        assert!(result.truncated);
        assert!(search(&ctx, &"x".repeat(MAX_QUERY_BYTES + 1), Scopes::default()).is_err());
    }

    #[test]
    fn scopes_select_folders() {
        let (_dir, ctx) = fixture();
        let archive = Scopes {
            archive: true,
            ..Scopes::default()
        };
        assert_eq!(
            paths(&search(&ctx, "dns move", archive).unwrap().hits),
            vec!["ops/archive/2026-01-01-dns-move.md"]
        );
        assert!(
            search(&ctx, "dns move", Scopes::default())
                .unwrap()
                .hits
                .is_empty()
        );
        let projects = Scopes {
            projects: true,
            ..Scopes::default()
        };
        assert!(search(&ctx, "deploy", projects).unwrap().hits.is_empty());
    }
}
