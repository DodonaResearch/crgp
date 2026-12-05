use std::path::Path;

use crate::config::Context;
use crate::error::{Error, Result};

pub fn validate_rel(rel: &str) -> Result<String> {
    let trimmed = rel.trim();
    if trimmed.is_empty() {
        return Err(Error::Path("is empty".into()));
    }
    if trimmed.contains('\0')
        || trimmed.contains('\\')
        || trimmed.contains('\n')
        || crate::text::has_hidden(trimmed)
    {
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

pub fn case_collision<'a, I>(existing: I, new: &str) -> Option<&'a str>
where
    I: IntoIterator<Item = &'a str>,
{
    let lower = new.to_lowercase();
    existing
        .into_iter()
        .find(|e| *e != new && e.to_lowercase() == lower)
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
    fn detects_case_insensitive_collisions() {
        let existing = ["ops/deploy.md", "ops/DNS.md", "OPERATIONS.md"];
        assert_eq!(
            case_collision(existing, "ops/Deploy.md"),
            Some("ops/deploy.md")
        );
        assert_eq!(case_collision(existing, "ops/dns.md"), Some("ops/DNS.md"));
        assert_eq!(
            case_collision(existing, "operations.md"),
            Some("OPERATIONS.md")
        );
        assert_eq!(case_collision(existing, "ops/deploy.md"), None);
        assert_eq!(case_collision(existing, "ops/new.md"), None);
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
            "ops/a\nb.md",
            "ops/a\u{1b}[2J.md",
            "ops/a\u{200b}.md",
            "ops/\u{202e}dm.a",
        ] {
            assert!(validate_rel(bad).is_err(), "{bad:?}");
        }
    }
}
