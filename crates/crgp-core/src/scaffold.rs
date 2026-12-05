use std::path::{Path, PathBuf};

use jiff::civil::Date;

use crate::error::{Error, Result, io_at};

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

pub fn init(dir: &Path, force: bool, today: Date) -> Result<Vec<PathBuf>> {
    let files = planned(today);
    if !force {
        let existing: Vec<String> = files
            .iter()
            .filter(|(rel, _)| dir.join(rel).exists())
            .map(|(rel, _)| rel.clone())
            .collect();
        if !existing.is_empty() {
            return Err(Error::Exists(format!(
                "refusing to overwrite existing files in {} (use --force): {}",
                dir.display(),
                existing.join(", ")
            )));
        }
    }
    let mut written = Vec::new();
    for (rel, body) in files {
        let path = dir.join(&rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(io_at(parent))?;
        }
        std::fs::write(&path, body).map_err(io_at(&path))?;
        written.push(path);
    }
    Ok(written)
}
