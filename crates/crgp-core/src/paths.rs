use std::path::{Path, PathBuf};

use crate::config::Context;
use crate::error::{Error, Result};

pub fn validate_rel(rel: &str) -> Result<String> {
    let trimmed = rel.trim();
    if trimmed.is_empty() {
        return Err(Error::Path("is empty".into()));
    }
    if trimmed.contains('\0') || trimmed.contains('\\') {
        return Err(Error::Path(format!(
            "{rel:?} contains a forbidden character"
        )));
    }
    if trimmed.starts_with('/') || trimmed.starts_with('~') || Path::new(trimmed).is_absolute() {
        return Err(Error::Path(format!(
            "{rel:?} is absolute; give a path relative to the context root"
        )));
    }
    if trimmed.len() >= 2 && trimmed.as_bytes()[1] == b':' {
        return Err(Error::Path(format!("{rel:?} names a drive")));
    }
    let mut parts = Vec::new();
    for part in trimmed.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                return Err(Error::Path(format!(
                    "{rel:?} contains '..'; traversal is not allowed"
                )));
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        return Err(Error::Path(format!("{rel:?} names no file")));
    }
    Ok(parts.join("/"))
}

pub fn scoped_rel(ctx: &Context, rel: &str) -> Result<String> {
    let clean = validate_rel(rel)?;
    if !ctx.in_scope(&clean) {
        return Err(Error::Path(format!(
            "{clean:?} is not a context file (the index, the orchestration file, or a file under {}, {} or {})",
            ctx.topics_dir(),
            ctx.projects_dir(),
            ctx.archive_dir()
        )));
    }
    Ok(clean)
}

pub fn resolve_existing(ctx: &Context, rel: &str) -> Result<PathBuf> {
    let clean = scoped_rel(ctx, rel)?;
    let root = std::fs::canonicalize(&ctx.root)
        .map_err(|e| Error::Path(format!("context root {}: {e}", ctx.root.display())))?;
    let path = ctx.root.join(&clean);
    let real = std::fs::canonicalize(&path)
        .map_err(|_| Error::Path(format!("{clean:?} does not exist")))?;
    let inside = real
        .strip_prefix(&root)
        .map_err(|_| Error::Path(format!("{clean:?} resolves outside the context root")))?;
    let inside = crate::model::rel_string(inside);
    if !ctx.in_scope(&inside) {
        return Err(Error::Path(format!(
            "{clean:?} resolves to {inside:?}, which is not a context file"
        )));
    }
    if !real.is_file() {
        return Err(Error::Path(format!("{clean:?} is not a file")));
    }
    Ok(real)
}

pub fn writable_target(ctx: &Context, rel: &str) -> Result<PathBuf> {
    let clean = scoped_rel(ctx, rel)?;
    let root = std::fs::canonicalize(&ctx.root)
        .map_err(|e| Error::Path(format!("context root {}: {e}", ctx.root.display())))?;
    let path = root.join(&clean);
    if let Ok(meta) = std::fs::symlink_metadata(&path)
        && meta.file_type().is_symlink()
    {
        return Err(Error::Path(format!(
            "{clean:?} is a symbolic link; refusing to write through it"
        )));
    }
    let mut ancestor = path.parent();
    while let Some(dir) = ancestor {
        if dir.exists() {
            let real = std::fs::canonicalize(dir)
                .map_err(|e| Error::Path(format!("{}: {e}", dir.display())))?;
            if !real.starts_with(&root) {
                return Err(Error::Path(format!(
                    "{clean:?} would be written outside the context root"
                )));
            }
            break;
        }
        ancestor = dir.parent();
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_plain_relative_paths() {
        assert_eq!(validate_rel("ops/a.md").unwrap(), "ops/a.md");
        assert_eq!(validate_rel("./ops/./a.md").unwrap(), "ops/a.md");
    }

    #[test]
    fn rejects_absolute_and_traversal() {
        for bad in [
            "/etc/passwd",
            "~/x.md",
            "../x.md",
            "ops/../../x.md",
            "",
            ".",
            "C:/x.md",
            "ops\\a.md",
            "a\0b",
        ] {
            assert!(validate_rel(bad).is_err(), "{bad:?}");
        }
    }
}
