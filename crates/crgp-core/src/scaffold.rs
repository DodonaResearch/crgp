use std::path::{Path, PathBuf};

use jiff::civil::Date;

use crate::error::{Error, Result, io_at};
use crate::fsx::{self, Dir, EntryKind};

struct Template {
    path: &'static str,
    body: &'static str,
}

const TEMPLATES: &[Template] = &[
    Template {
        path: "crgp.toml",
        body: include_str!("../templates/crgp.toml"),
    },
    Template {
        path: "OPERATIONS.md",
        body: include_str!("../templates/OPERATIONS.md"),
    },
    Template {
        path: "ORCHESTRATE.md",
        body: include_str!("../templates/ORCHESTRATE.md"),
    },
    Template {
        path: "ops/deployment.md",
        body: include_str!("../templates/ops/deployment.md"),
    },
    Template {
        path: "ops/projects/README.md",
        body: include_str!("../templates/ops/projects/README.md"),
    },
    Template {
        path: "ops/archive/{{today}}-context-created.md",
        body: include_str!("../templates/ops/archive/context-created.md"),
    },
    Template {
        path: "AGENTS.md",
        body: include_str!("../templates/AGENTS.md"),
    },
];

fn fill(text: &str, today: Date) -> String {
    text.replace("{{today}}", &today.to_string())
}

pub fn planned(today: Date) -> Vec<(String, String)> {
    TEMPLATES
        .iter()
        .map(|t| (fill(t.path, today), fill(t.body, today)))
        .collect()
}

pub fn open_or_create_root(dir: &Path) -> std::io::Result<Dir> {
    let absolute = if dir.is_absolute() {
        dir.to_path_buf()
    } else {
        std::env::current_dir()?.join(dir)
    };
    match absolute.components().next_back() {
        Some(std::path::Component::Normal(name)) => {
            let name = name.to_str().ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::InvalidInput, "folder name is not UTF-8")
            })?;
            let parent = absolute.parent().unwrap_or(Path::new("/"));
            std::fs::create_dir_all(parent)?;
            let parent = Dir::open_root(&std::fs::canonicalize(parent)?)?;
            parent.create_dir(name, fsx::dir_mode())
        }
        _ => crate::config::open_root_handle(&absolute).map(|(_, dir)| dir),
    }
}

fn refuse(rel: &str, why: &str) -> Error {
    Error::Refused(format!("refusing to write {rel}: {why}"))
}

pub fn init(dir: &Path, force: bool, today: Date) -> Result<Vec<PathBuf>> {
    let files = planned(today);
    let root = open_or_create_root(dir).map_err(|e| {
        Error::Refused(format!(
            "cannot use {} as a context root: {e}",
            dir.display()
        ))
    })?;
    let mut existing = Vec::new();
    for (rel, _) in &files {
        let (parents, name) = fsx::split(rel);
        let mut walked = root.try_clone().map_err(io_at(dir))?;
        let mut present = true;
        for part in &parents {
            match walked.kind(part).map_err(io_at(dir))? {
                Some(EntryKind::Dir) => {
                    walked = walked.sub(part).map_err(io_at(dir))?;
                }
                None => {
                    present = false;
                    break;
                }
                Some(EntryKind::Symlink) => {
                    return Err(refuse(rel, &format!("{part} is a symbolic link")));
                }
                Some(_) => return Err(refuse(rel, &format!("{part} is not a folder"))),
            }
        }
        if !present {
            continue;
        }
        match walked.kind(name).map_err(io_at(dir))? {
            None => {}
            Some(EntryKind::File) => {
                if walked
                    .has_extra_links(name)
                    .map_err(io_at(dir))?
                    .unwrap_or(false)
                {
                    return Err(refuse(rel, "it has more than one hard link"));
                }
                existing.push(rel.clone());
            }
            Some(EntryKind::Symlink) => return Err(refuse(rel, "it is a symbolic link")),
            Some(_) => return Err(refuse(rel, "it is not a regular file")),
        }
    }
    if !force && !existing.is_empty() {
        return Err(Error::Exists(format!(
            "refusing to overwrite existing files in {} (use --force): {}",
            dir.display(),
            existing.join(", ")
        )));
    }
    let mut written = Vec::new();
    for (rel, body) in files {
        let (parent, name) = fsx::parent_of(&root, &rel, true).map_err(io_at(dir))?;
        let result = if existing.contains(&rel) {
            parent.write_atomic(&name, body.as_bytes())
        } else {
            parent
                .write_new(&name, body.as_bytes())
                .and_then(|()| parent.sync())
        };
        result.map_err(|e| refuse(&rel, &e.to_string()))?;
        written.push(dir.join(&rel));
    }
    Ok(written)
}
