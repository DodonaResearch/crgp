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

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub entries: Vec<SnapEntry>,
    pub missing: Vec<String>,
}

fn decode(bytes: Vec<u8>) -> std::result::Result<String, String> {
    String::from_utf8(bytes).map_err(|_| "is not valid UTF-8".to_string())
}

fn problem(e: ReadError) -> String {
    e.to_string()
}

pub fn open_root(ctx: &Context) -> Result<Dir> {
    Dir::open_root(&ctx.root).map_err(|e| Error::Io {
        path: ctx.root.clone(),
        source: e,
    })
}

fn state_id(ctx: &Context, root: &Dir) -> Option<(u64, u64)> {
    let dir = match ctx.state_rel() {
        Some(rel) if !rel.is_empty() => root.sub_path(&rel, false).ok()?,
        _ => Dir::open_absolute(&ctx.state_dir(), false).ok()?,
    };
    dir.id().ok()
}

struct Walker<'a> {
    ctx: &'a Context,
    state: Option<(u64, u64)>,
    state_rel: Option<String>,
    count: usize,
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
                    let content = dir
                        .read_file(&entry.name, self.ctx.config.limits.max_file_bytes)
                        .map_err(problem)
                        .and_then(decode);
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
        let mut walker = Walker {
            ctx,
            state: state_id(ctx, root),
            state_rel: ctx.state_rel().filter(|s| !s.is_empty()),
            count: 0,
            entries: Vec::new(),
            truncated: false,
        };
        for scope in ctx.scope_dirs() {
            match root.sub_path(scope, false) {
                Ok(dir) => walker.walk(&dir, scope)?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => walker.entries.push(SnapEntry {
                    rel: scope.to_string(),
                    content: Err(e.to_string()),
                }),
            }
        }
        let mut snap = Snapshot {
            entries: walker.entries,
            missing: Vec::new(),
        };
        for rel in ctx.root_files() {
            match fsx::read_rel(root, rel, ctx.config.limits.max_file_bytes) {
                Ok(bytes) => snap.entries.push(SnapEntry {
                    rel: rel.to_string(),
                    content: decode(bytes),
                }),
                Err(ReadError::Missing) => snap.missing.push(rel.to_string()),
                Err(e) => snap.entries.push(SnapEntry {
                    rel: rel.to_string(),
                    content: Err(problem(e)),
                }),
            }
        }
        Ok(snap)
    }

    pub fn text(&self, rel: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|e| e.rel == rel)
            .and_then(|e| e.content.as_deref().ok())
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
        let mut scoped: Vec<SnapEntry> = Vec::new();
        let mut roots: Vec<SnapEntry> = Vec::new();
        let root_files = ctx.root_files();
        for e in &self.entries {
            if root_files.contains(&e.rel.as_str()) {
                roots.push(e.clone());
            } else {
                scoped.push(e.clone());
            }
        }
        let mut missing = self.missing.clone();
        for change in changes {
            let target = if root_files.contains(&change.path.as_str()) {
                &mut roots
            } else {
                &mut scoped
            };
            target.retain(|e| e.rel != change.path);
            if let Some(after) = &change.after {
                target.push(SnapEntry {
                    rel: change.path.clone(),
                    content: Ok(after.clone()),
                });
                missing.retain(|m| m != &change.path);
            } else if root_files.contains(&change.path.as_str()) {
                missing.push(change.path.clone());
            }
        }
        scoped.sort_by(|a, b| {
            a.rel
                .split('/')
                .collect::<Vec<_>>()
                .cmp(&b.rel.split('/').collect::<Vec<_>>())
        });
        roots.sort_by_key(|e| root_files.iter().position(|r| *r == e.rel));
        scoped.extend(roots);
        Snapshot {
            entries: scoped,
            missing,
        }
    }
}
