use std::path::Path;

use serde::Serialize;

use crate::config::Context;
use crate::error::Result;
use crate::frontmatter::{self, Fields};
use crate::model::read_lossy;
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

fn markdown_in(root: &Path, dir: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root.join(dir)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".md"))
        .collect();
    names.sort();
    names.into_iter().map(|n| format!("{dir}/{n}")).collect()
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

pub fn search(ctx: &Context, text: &str, scopes: Scopes) -> Result<Vec<Hit>> {
    let needle = text.to_lowercase();
    let scopes = scopes.or_default();
    let mut paths = Vec::new();
    if scopes.topics {
        paths.extend(markdown_in(&ctx.root, ctx.topics_dir()));
    }
    if scopes.projects {
        paths.extend(markdown_in(&ctx.root, ctx.projects_dir()));
    }
    if scopes.archive {
        paths.extend(markdown_in(&ctx.root, ctx.archive_dir()));
    }
    let mut hits = Vec::new();
    for rel in paths {
        let content = read_lossy(&ctx.root.join(&rel))?;
        let (fields, body) = frontmatter::parse_lenient(&content);
        if haystack(&fields)
            .iter()
            .any(|h| h.to_lowercase().contains(&needle))
        {
            hits.push(Hit {
                path: rel,
                heading: None,
            });
            continue;
        }
        for line in split_lines(body) {
            if line.starts_with('#') && line.to_lowercase().contains(&needle) {
                hits.push(Hit {
                    path: rel.clone(),
                    heading: Some(line.trim_start_matches('#').trim().to_string()),
                });
            }
        }
    }
    Ok(hits)
}
