use std::path::Path;

use serde::Serialize;

use crate::config::Context;
use crate::error::{Error, Result};
use crate::frontmatter::{self, Fields};
use crate::fsx::{self, ReadError};
use crate::paths::scoped_rel;
use crate::snapshot::{Snapshot, open_root, state_id};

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

pub fn describe_snapshot(ctx: &Context, snap: &Snapshot) -> Vec<ContextFile> {
    let mut out: Vec<ContextFile> = Vec::new();
    let roots = ctx.root_files();
    for rel in &roots {
        if let (Some(text), Some(kind)) = (snap.text(rel), ctx.kind_of(rel)) {
            out.push(describe(ctx, rel, kind, text));
        }
    }
    for (rel, kind, text) in snap.files_of(ctx) {
        if roots.contains(&rel) || !rel.ends_with(".md") || rel.contains(".conflict-") {
            continue;
        }
        out.push(describe(ctx, rel, kind, text));
    }
    out
}

pub fn context_files(ctx: &Context) -> Result<Vec<ContextFile>> {
    Ok(describe_snapshot(ctx, &Snapshot::take(ctx)?))
}

pub fn read_context_file(ctx: &Context, rel: &str) -> Result<String> {
    let clean = scoped_rel(ctx, rel)?;
    let root = open_root(ctx)?;
    let state = state_id(ctx, &root);
    match fsx::read_guarded(&root, &clean, ctx.config.limits.max_file_bytes, state) {
        Ok(bytes) => String::from_utf8(bytes)
            .map_err(|_| Error::Path(format!("{clean:?} is not valid UTF-8"))),
        Err(ReadError::Io(e)) => Err(Error::Io {
            path: ctx.root.join(&clean),
            source: e,
        }),
        Err(e) => Err(Error::Path(format!("{clean:?} {e}"))),
    }
}
