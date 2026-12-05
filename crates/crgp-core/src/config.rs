use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result, io_at};
use crate::model::Kind;

pub const CONFIG_FILE: &str = "crgp.toml";
pub const ROOT_ENV: &str = "CRGP_ROOT";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub index: String,
    pub orchestration: String,
    pub topics: String,
    pub projects: String,
    pub archive: String,
    pub state: String,
    pub limits: Limits,
    pub text: TextRules,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    pub index_lines: usize,
    pub task_load_tokens: usize,
    pub freshness_days: i64,
    pub chars_per_token: usize,
    pub stall_days: i64,
    pub max_file_bytes: u64,
    pub max_amendment_bytes: u64,
    pub max_files: usize,
    pub max_waiting_proposals: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TextRules {
    pub banned_chars: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            index: "OPERATIONS.md".into(),
            orchestration: "ORCHESTRATE.md".into(),
            topics: "ops".into(),
            projects: "ops/projects".into(),
            archive: "ops/archive".into(),
            state: ".crgp".into(),
            limits: Limits::default(),
            text: TextRules::default(),
        }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            index_lines: 150,
            task_load_tokens: 10000,
            freshness_days: 90,
            chars_per_token: 4,
            stall_days: 3,
            max_file_bytes: 1_048_576,
            max_amendment_bytes: 4_194_304,
            max_files: 10_000,
            max_waiting_proposals: 20,
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Config> {
        let config: Config = toml::from_str(text).map_err(|e| Error::Config(e.to_string()))?;
        Ok(config)
    }

    pub fn load(root: &Path) -> Result<Config> {
        let path = root.join(CONFIG_FILE);
        if !path.is_file() {
            return Ok(Config::default());
        }
        let text = std::fs::read_to_string(&path).map_err(io_at(&path))?;
        Config::parse(&text)
    }
}

#[derive(Debug, Clone)]
pub struct Context {
    pub root: PathBuf,
    pub config: Config,
    index: String,
    orchestration: Option<String>,
    topics: String,
    projects: String,
    archive: String,
    banned: Vec<char>,
}

impl Context {
    pub fn open(root: impl Into<PathBuf>) -> Result<Context> {
        let root = root.into();
        let config = Config::load(&root)?;
        Context::with_config(root, config)
    }

    pub fn with_config(root: impl Into<PathBuf>, config: Config) -> Result<Context> {
        let root = root.into();
        let index = clean_file(&config.index, "index")?;
        let orchestration = if config.orchestration.trim().is_empty() {
            None
        } else {
            Some(clean_file(&config.orchestration, "orchestration")?)
        };
        let topics = clean_dir(&config.topics, "topics")?;
        let projects = clean_dir(&config.projects, "projects")?;
        let archive = clean_dir(&config.archive, "archive")?;
        validate_limits(&config.limits)?;
        if config.state.trim().is_empty() {
            return Err(Error::Config("state must name a folder".into()));
        }
        let banned = config
            .text
            .banned_chars
            .iter()
            .map(|s| parse_code_point(s))
            .collect::<Result<Vec<char>>>()?;
        let ctx = Context {
            root,
            config,
            index,
            orchestration,
            topics,
            projects,
            archive,
            banned,
        };
        ctx.validate_state()?;
        Ok(ctx)
    }

    pub fn discover(explicit: Option<&Path>) -> Result<Context> {
        Context::open(discover_root(explicit)?)
    }

    pub fn index(&self) -> &str {
        &self.index
    }

    pub fn orchestration(&self) -> Option<&str> {
        self.orchestration.as_deref()
    }

    pub fn topics_dir(&self) -> &str {
        &self.topics
    }

    pub fn projects_dir(&self) -> &str {
        &self.projects
    }

    pub fn archive_dir(&self) -> &str {
        &self.archive
    }

    pub fn banned_chars(&self) -> &[char] {
        &self.banned
    }

    pub fn root_files(&self) -> Vec<&str> {
        let mut files = vec![self.index.as_str()];
        if let Some(o) = &self.orchestration {
            files.push(o.as_str());
        }
        files
    }

    pub fn state_dir(&self) -> PathBuf {
        let state = self.config.state.trim();
        if let Some(rest) = state.strip_prefix("~/") {
            return home_dir().join(rest);
        }
        if state == "~" {
            return home_dir();
        }
        let path = Path::new(state);
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.root.join(path)
        }
    }

    fn validate_state(&self) -> Result<()> {
        let state = lexical_path(&self.state_dir());
        let root = lexical_path(&self.root);
        if root.starts_with(&state) {
            return Err(Error::Config(format!(
                "state {} is or contains the context root",
                self.config.state
            )));
        }
        if let Ok(rel) = state.strip_prefix(&root) {
            let rel = rel.to_string_lossy().replace('\\', "/");
            for other in self.scope_dirs().into_iter().chain(self.root_files()) {
                if rel == other || under(&rel, other) || under(other, &rel) {
                    return Err(Error::Config(format!(
                        "state {} overlaps the context path {other}",
                        self.config.state
                    )));
                }
            }
        }
        Ok(())
    }

    pub fn state_rel(&self) -> Option<String> {
        let state = self.state_dir();
        let rel = state.strip_prefix(&self.root).ok()?;
        Some(rel.to_string_lossy().replace('\\', "/"))
    }

    pub fn kind_of(&self, rel: &str) -> Option<Kind> {
        if rel == self.index {
            return Some(Kind::Index);
        }
        if self.orchestration.as_deref() == Some(rel) {
            return Some(Kind::Orchestration);
        }
        if under(rel, &self.archive) {
            return Some(Kind::Archive);
        }
        if rel == format!("{}/README.md", self.projects) {
            return Some(Kind::Readme);
        }
        if under(rel, &self.projects) {
            return Some(Kind::Project);
        }
        if under(rel, &self.topics) {
            return Some(Kind::Topic);
        }
        None
    }

    pub fn in_scope(&self, rel: &str) -> bool {
        if let Some(state) = self.state_rel()
            && !state.is_empty()
            && (rel == state || under(rel, &state))
        {
            return false;
        }
        self.kind_of(rel).is_some()
    }

    pub fn scope_dirs(&self) -> Vec<&str> {
        let mut dirs: Vec<&str> = Vec::new();
        for d in [&self.topics, &self.projects, &self.archive] {
            if !dirs
                .iter()
                .any(|seen| *seen == d.as_str() || under(d, seen))
            {
                dirs.retain(|seen| !under(seen, d));
                dirs.push(d.as_str());
            }
        }
        dirs
    }

    pub fn rel_from_index(&self, rel: &str) -> String {
        let index_dir: Vec<&str> = parent_parts(&self.index);
        let target: Vec<&str> = rel.split('/').collect();
        let common = index_dir
            .iter()
            .zip(target.iter())
            .take_while(|(a, b)| a == b)
            .count();
        let mut parts: Vec<&str> = vec![".."; index_dir.len() - common];
        parts.extend(&target[common..]);
        parts.join("/")
    }
}

pub const MAX_DAYS: i64 = 36_500;

fn validate_limits(limits: &Limits) -> Result<()> {
    let positive = [
        ("chars_per_token", limits.chars_per_token as u64),
        ("index_lines", limits.index_lines as u64),
        ("task_load_tokens", limits.task_load_tokens as u64),
        ("max_file_bytes", limits.max_file_bytes),
        ("max_amendment_bytes", limits.max_amendment_bytes),
        ("max_files", limits.max_files as u64),
        ("max_waiting_proposals", limits.max_waiting_proposals as u64),
    ];
    for (name, value) in positive {
        if value == 0 {
            return Err(Error::Config(format!("limits.{name} must be at least 1")));
        }
    }
    for (name, value) in [
        ("freshness_days", limits.freshness_days),
        ("stall_days", limits.stall_days),
    ] {
        if !(0..=MAX_DAYS).contains(&value) {
            return Err(Error::Config(format!(
                "limits.{name} must be between 0 and {MAX_DAYS}"
            )));
        }
    }
    Ok(())
}

fn parent_parts(rel: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = rel.split('/').collect();
    parts.pop();
    parts
}

pub(crate) fn under(rel: &str, dir: &str) -> bool {
    rel.len() > dir.len() && rel.starts_with(dir) && rel.as_bytes()[dir.len()] == b'/'
}

fn clean_rel(value: &str, what: &str) -> Result<String> {
    let trimmed = value.trim().trim_end_matches('/');
    let trimmed = trimmed.strip_prefix("./").unwrap_or(trimmed);
    if trimmed.is_empty() || trimmed == "." {
        return Err(Error::Config(format!(
            "{what} must name a path inside the context root"
        )));
    }
    if trimmed.starts_with('/') || trimmed.starts_with('~') || trimmed.contains('\\') {
        return Err(Error::Config(format!(
            "{what} must be relative to the context root: {value}"
        )));
    }
    if trimmed
        .split('/')
        .any(|p| p.is_empty() || p == "." || p == "..")
    {
        return Err(Error::Config(format!(
            "{what} must not contain empty, '.' or '..' parts: {value}"
        )));
    }
    Ok(trimmed.to_string())
}

fn clean_file(value: &str, what: &str) -> Result<String> {
    clean_rel(value, what)
}

fn clean_dir(value: &str, what: &str) -> Result<String> {
    clean_rel(value, what)
}

pub fn parse_code_point(value: &str) -> Result<char> {
    let hex = value
        .strip_prefix("U+")
        .or_else(|| value.strip_prefix("u+"))
        .ok_or_else(|| {
            Error::Config(format!(
                "banned character {value:?} must be written as a code point such as \"U+2014\""
            ))
        })?;
    u32::from_str_radix(hex, 16)
        .ok()
        .and_then(char::from_u32)
        .ok_or_else(|| {
            Error::Config(format!(
                "banned character {value:?} is not a valid code point"
            ))
        })
}

fn lexical_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn expand_tilde(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if text == "~" {
        return home_dir();
    }
    if let Some(rest) = text.strip_prefix("~/") {
        return home_dir().join(rest);
    }
    path.to_path_buf()
}

pub fn discover_root(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(dir) = explicit {
        return Ok(expand_tilde(dir));
    }
    if let Some(env) = std::env::var_os(ROOT_ENV).filter(|v| !v.is_empty()) {
        return Ok(expand_tilde(Path::new(&env)));
    }
    let cwd = std::env::current_dir().map_err(io_at(Path::new(".")))?;
    let mut dir = cwd.as_path();
    loop {
        if dir.join(CONFIG_FILE).is_file() {
            return Ok(dir.to_path_buf());
        }
        match dir.parent() {
            Some(parent) => dir = parent,
            None => return Ok(cwd),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_apply_to_missing_keys() {
        let config = Config::parse("index = \"INDEX.md\"\n[limits]\nindex_lines = 80\n").unwrap();
        assert_eq!(config.index, "INDEX.md");
        assert_eq!(config.topics, "ops");
        assert_eq!(config.limits.index_lines, 80);
        assert_eq!(config.limits.task_load_tokens, 10000);
        assert_eq!(config.limits.stall_days, 3);
        assert!(config.text.banned_chars.is_empty());
    }

    #[test]
    fn rejects_out_of_range_limits() {
        for text in [
            "[limits]\nstall_days = -1\n",
            "[limits]\nstall_days = 9223372036854775807\n",
            "[limits]\nfreshness_days = 100000\n",
            "[limits]\nmax_file_bytes = 0\n",
            "[limits]\nchars_per_token = 0\n",
        ] {
            let config = Config::parse(text).unwrap();
            assert!(Context::with_config("/tmp/x", config).is_err(), "{text}");
        }
    }

    #[test]
    fn rejects_unknown_keys() {
        assert!(Config::parse("indexx = \"a.md\"\n").is_err());
    }

    #[test]
    fn parses_banned_code_points() {
        let mut config = Config::default();
        config.text.banned_chars = vec!["U+2014".into(), "U+0041".into()];
        let ctx = Context::with_config("/tmp/x", config).unwrap();
        assert_eq!(ctx.banned_chars(), &['\u{2014}', 'A']);
        let mut bad = Config::default();
        bad.text.banned_chars = vec!["2014".into()];
        assert!(Context::with_config("/tmp/x", bad).is_err());
    }

    #[test]
    fn rejects_paths_leaving_the_root() {
        for value in ["../ops", "/etc", "~/ops", "ops/../x", "."] {
            let config = Config {
                topics: value.into(),
                ..Config::default()
            };
            assert!(Context::with_config("/tmp/x", config).is_err(), "{value}");
        }
    }

    #[test]
    fn classifies_files_by_folder() {
        let ctx = Context::with_config("/tmp/x", Config::default()).unwrap();
        assert_eq!(ctx.kind_of("OPERATIONS.md"), Some(Kind::Index));
        assert_eq!(ctx.kind_of("ORCHESTRATE.md"), Some(Kind::Orchestration));
        assert_eq!(ctx.kind_of("ops/deploy.md"), Some(Kind::Topic));
        assert_eq!(ctx.kind_of("ops/projects/README.md"), Some(Kind::Readme));
        assert_eq!(ctx.kind_of("ops/projects/a.md"), Some(Kind::Project));
        assert_eq!(
            ctx.kind_of("ops/archive/2026-01-01.md"),
            Some(Kind::Archive)
        );
        assert_eq!(ctx.kind_of("README.md"), None);
        assert_eq!(ctx.kind_of("opsx/a.md"), None);
        assert_eq!(ctx.scope_dirs(), vec!["ops"]);
    }

    #[test]
    fn rejects_state_overlapping_the_context() {
        for state in [
            ".",
            "",
            "./",
            "ops",
            "ops/.state",
            "ops/projects/x",
            "OPERATIONS.md",
            "/tmp",
            "/tmp/x",
            "..",
            "/",
        ] {
            let config = Config {
                state: state.into(),
                ..Config::default()
            };
            assert!(Context::with_config("/tmp/x", config).is_err(), "{state:?}");
        }
        for state in [".crgp", "state", "/var/lib/crgp", "/tmp/xy"] {
            let config = Config {
                state: state.into(),
                ..Config::default()
            };
            assert!(Context::with_config("/tmp/x", config).is_ok(), "{state:?}");
        }
    }

    #[test]
    fn state_paths_expand() {
        let config = Config {
            state: "/var/lib/crgp".into(),
            ..Config::default()
        };
        let ctx = Context::with_config("/tmp/x", config).unwrap();
        assert_eq!(ctx.state_dir(), PathBuf::from("/var/lib/crgp"));
        let ctx = Context::with_config("/tmp/x", Config::default()).unwrap();
        assert_eq!(ctx.state_dir(), PathBuf::from("/tmp/x/.crgp"));
        assert_eq!(ctx.state_rel().as_deref(), Some(".crgp"));
    }

    #[test]
    fn computes_links_relative_to_the_index() {
        let ctx = Context::with_config("/tmp/x", Config::default()).unwrap();
        assert_eq!(ctx.rel_from_index("ops/a.md"), "ops/a.md");
        let config = Config {
            index: "context/INDEX.md".into(),
            ..Config::default()
        };
        let ctx = Context::with_config("/tmp/x", config).unwrap();
        assert_eq!(ctx.rel_from_index("context/topics/a.md"), "topics/a.md");
        assert_eq!(ctx.rel_from_index("ops/a.md"), "../ops/a.md");
    }
}
