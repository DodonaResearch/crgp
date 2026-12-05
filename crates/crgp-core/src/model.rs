use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Serialize;
use walkdir::WalkDir;

use crate::config::Context;
use crate::error::{Result, io_at};
use crate::frontmatter::{self, Fields};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Index,
    Orchestration,
    Topic,
    Project,
    Readme,
    Archive,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Index => "index",
            Kind::Orchestration => "orchestration",
            Kind::Topic => "topic",
            Kind::Project => "project",
            Kind::Readme => "readme",
            Kind::Archive => "archive",
        }
    }

    pub fn has_frontmatter(self) -> bool {
        !matches!(self, Kind::Index | Kind::Orchestration)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ContextFile {
    pub path: String,
    pub kind: Kind,
    pub title: Option<String>,
    pub purpose: Option<String>,
    pub routes: Vec<String>,
    pub repos: Vec<String>,
    pub last_verified: Option<String>,
    pub tokens: usize,
}

pub(crate) fn rel_string(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

pub(crate) fn walk_scope(ctx: &Context, root: &Path) -> Vec<(String, PathBuf)> {
    let state = ctx.state_dir();
    let mut seen: BTreeSet<Vec<String>> = BTreeSet::new();
    for dir in ctx.scope_dirs() {
        let base = root.join(dir);
        if !base.is_dir() {
            continue;
        }
        for entry in WalkDir::new(&base)
            .follow_links(false)
            .into_iter()
            .flatten()
        {
            let path = entry.path();
            if path.starts_with(&state) || path.is_dir() || !path.exists() {
                continue;
            }
            let Ok(rel) = path.strip_prefix(root) else {
                continue;
            };
            seen.insert(
                rel.components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect(),
            );
        }
    }
    seen.into_iter()
        .map(|parts| {
            let rel = parts.join("/");
            let path = root.join(&rel);
            (rel, path)
        })
        .collect()
}

pub fn read_lossy(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).map_err(io_at(path))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn describe(ctx: &Context, rel: &str, kind: Kind, text: &str) -> ContextFile {
    let fields: Fields = if kind.has_frontmatter() {
        frontmatter::parse_lenient(text).0
    } else {
        Fields::new()
    };
    let title = frontmatter::string(&fields, "title")
        .map(str::to_string)
        .or_else(|| first_heading(text));
    ContextFile {
        path: rel.to_string(),
        kind,
        title,
        purpose: frontmatter::string(&fields, "purpose").map(str::to_string),
        routes: frontmatter::strings(&fields, "routes")
            .into_iter()
            .map(str::to_string)
            .collect(),
        repos: frontmatter::strings(&fields, "repos")
            .into_iter()
            .map(str::to_string)
            .collect(),
        last_verified: frontmatter::string(&fields, "last_verified").map(str::to_string),
        tokens: crate::text::tokens(text, ctx.config.limits.chars_per_token),
    }
}

fn first_heading(text: &str) -> Option<String> {
    text.lines()
        .find(|l| l.starts_with("# "))
        .map(|l| l.trim_start_matches('#').trim().to_string())
}

pub fn context_files(ctx: &Context) -> Result<Vec<ContextFile>> {
    let mut out = Vec::new();
    for rel in ctx.root_files() {
        let path = ctx.root.join(rel);
        if path.is_file() {
            let kind = ctx.kind_of(rel).unwrap_or(Kind::Index);
            out.push(describe(ctx, rel, kind, &read_lossy(&path)?));
        }
    }
    for (rel, path) in walk_scope(ctx, &ctx.root) {
        if !rel.ends_with(".md") || rel.contains(".conflict-") {
            continue;
        }
        if let Some(kind) = ctx.kind_of(&rel) {
            out.push(describe(ctx, &rel, kind, &read_lossy(&path)?));
        }
    }
    Ok(out)
}
