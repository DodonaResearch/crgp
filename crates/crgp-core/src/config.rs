use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result, io_at};
use crate::fsx::{Dir, ReadError};
use crate::model::Kind;
use std::sync::{Arc, Mutex};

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
    pub max_context_bytes: u64,
    pub max_search_results: usize,
    pub max_route_results: usize,
    pub mcp_concurrency: usize,
    pub max_response_bytes: u64,
    pub max_files_per_proposal: usize,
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
            max_context_bytes: 67_108_864,
            max_search_results: 200,
            max_route_results: 20,
            mcp_concurrency: 2,
            max_response_bytes: 8_388_608,
            max_files_per_proposal: 1000,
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
    resolved_root: PathBuf,
    handle: Option<Arc<Dir>>,
    state: StateLocation,
    state_handle: Arc<Mutex<Option<Arc<Dir>>>>,
    label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateLocation {
    Inside(String),
    Outside(PathBuf),
}

fn root_error(path: &Path, e: std::io::Error) -> Error {
    Error::Config(format!("context root {}: {e}", path.display()))
}

pub fn open_root_handle(path: &Path) -> std::io::Result<(PathBuf, Dir)> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    match absolute.components().next_back() {
        Some(std::path::Component::Normal(name)) => {
            let name = name.to_str().ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::InvalidInput, "root is not UTF-8")
            })?;
            let parent = absolute.parent().unwrap_or(Path::new("/"));
            let real_parent = std::fs::canonicalize(parent)?;
            let dir = Dir::open_root(&real_parent)?.sub(name)?;
            Ok((real_parent.join(name), dir))
        }
        _ => {
            let real = std::fs::canonicalize(&absolute)?;
            let dir = Dir::open_root(&real)?;
            Ok((real, dir))
        }
    }
}

impl Context {
    pub fn open(root: impl Into<PathBuf>) -> Result<Context> {
        let root = root.into();
        let (resolved, dir) = open_root_handle(&root).map_err(|e| root_error(&root, e))?;
        let config = match dir.read_file(CONFIG_FILE, 1_048_576) {
            Ok(bytes) => Config::parse(
                &String::from_utf8(bytes)
                    .map_err(|_| Error::Config(format!("{CONFIG_FILE} is not valid UTF-8")))?,
            )?,
            Err(ReadError::Missing) => Config::default(),
            Err(e) => return Err(Error::Config(format!("{CONFIG_FILE} {e}"))),
        };
        Context::build(root, config, Some((resolved, Arc::new(dir))))
    }

    pub fn with_config(root: impl Into<PathBuf>, config: Config) -> Result<Context> {
        let root = root.into();
        let opened = match open_root_handle(&root) {
            Ok((resolved, dir)) => Some((resolved, Arc::new(dir))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(root_error(&root, e)),
        };
        Context::build(root, config, opened)
    }

    fn build(
        root: PathBuf,
        config: Config,
        opened: Option<(PathBuf, Arc<Dir>)>,
    ) -> Result<Context> {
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
        let (resolved_root, handle) = match opened {
            Some((resolved, dir)) => (resolved, Some(dir)),
            None => (resolve(&root, true), None),
        };
        let state = locate_state(&config.state, &resolved_root, handle.as_deref())?;
        let ctx = Context {
            root,
            config,
            index,
            orchestration,
            topics,
            projects,
            archive,
            banned,
            resolved_root,
            handle,
            state,
            state_handle: Arc::new(Mutex::new(None)),
            label: crate::fsx::SELINUX_LABEL.to_string(),
        };
        if let StateLocation::Outside(path) = &ctx.state
            && let Ok(dir) = Dir::open_absolute(path, false)
        {
            *ctx.state_handle.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(dir));
        }
        ctx.validate_state()?;
        ctx.validate_root_files()?;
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
        match &self.state {
            StateLocation::Inside(rel) => self.resolved_root.join(rel),
            StateLocation::Outside(path) => path.clone(),
        }
    }

    pub fn state_location(&self) -> &StateLocation {
        &self.state
    }

    pub fn resolved_root(&self) -> &Path {
        &self.resolved_root
    }

    pub fn label_attribute(&self) -> &str {
        &self.label
    }

    pub fn with_label_attribute(mut self, name: &str) -> Context {
        self.label = name.to_string();
        self
    }

    pub fn external_state(&self, create: bool) -> std::io::Result<Option<Dir>> {
        let StateLocation::Outside(path) = &self.state else {
            return Ok(None);
        };
        let mut slot = self.state_handle.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(dir) = slot.as_ref() {
            return dir.try_clone().map(Some);
        }
        match Dir::open_absolute(path, create) {
            Ok(dir) => {
                let copy = dir.try_clone()?;
                *slot = Some(Arc::new(dir));
                Ok(Some(copy))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !create => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn root_handle(&self) -> std::io::Result<Dir> {
        match &self.handle {
            Some(dir) => dir.try_clone(),
            None => open_root_handle(&self.root).map(|(_, dir)| dir),
        }
    }

    fn validate_root_files(&self) -> Result<()> {
        let files = self.root_files();
        for (i, a) in files.iter().enumerate() {
            for b in &files[i + 1..] {
                if a == b || a.to_lowercase() == b.to_lowercase() {
                    return Err(Error::Config(format!(
                        "index and orchestration both name {a}; give each its own file"
                    )));
                }
            }
        }
        let Some(root) = &self.handle else {
            return Ok(());
        };
        let ids: Vec<(&str, Option<Id>)> = files
            .iter()
            .map(|rel| {
                let (parents, name) = crate::fsx::split(rel);
                let id = root
                    .sub_path(&parents.join("/"), false)
                    .ok()
                    .and_then(|dir| dir.entry_id(name).ok().flatten());
                (*rel, id)
            })
            .collect();
        for (i, (a, ida)) in ids.iter().enumerate() {
            for (b, idb) in &ids[i + 1..] {
                if ida.is_some() && ida == idb {
                    return Err(Error::Config(format!(
                        "{a} and {b} are the same file; give the index and orchestration their own files"
                    )));
                }
            }
        }
        Ok(())
    }

    fn validate_state(&self) -> Result<()> {
        let paths: Vec<&str> = self
            .scope_dirs()
            .into_iter()
            .chain(self.root_files())
            .collect();
        match &self.state {
            StateLocation::Inside(rel) => {
                for other in &paths {
                    if rel == other || under(rel, other) || under(other, rel) {
                        return Err(Error::Config(format!(
                            "state {} overlaps the context path {other}",
                            self.config.state
                        )));
                    }
                }
            }
            StateLocation::Outside(path) => {
                if self.resolved_root.starts_with(path) {
                    return Err(Error::Config(format!(
                        "state {} is or contains the context root",
                        self.config.state
                    )));
                }
            }
        }
        let root = &self.resolved_root;
        let state = self.state_dir();
        let state_lineage = lineage(&state, None);
        let root_lineage = lineage(root, None);
        let targets: Vec<(String, Lineage)> = paths
            .iter()
            .map(|p| (p.to_string(), lineage(&root.join(p), Some(root))))
            .collect();
        if let Some(problem) = overlap(&state_lineage, &root_lineage, &targets) {
            return Err(Error::Config(format!(
                "state {} {problem}",
                self.config.state
            )));
        }
        Ok(())
    }

    pub fn state_rel(&self) -> Option<String> {
        match &self.state {
            StateLocation::Inside(rel) => Some(rel.clone()),
            StateLocation::Outside(_) => None,
        }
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

    pub fn walked(&self, rel: &str) -> bool {
        self.scope_dirs().iter().any(|d| under(rel, d))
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
pub const MAX_MCP_CONCURRENCY: usize = 64;

fn validate_limits(limits: &Limits) -> Result<()> {
    let positive = [
        ("chars_per_token", limits.chars_per_token as u64),
        ("index_lines", limits.index_lines as u64),
        ("task_load_tokens", limits.task_load_tokens as u64),
        ("max_file_bytes", limits.max_file_bytes),
        ("max_amendment_bytes", limits.max_amendment_bytes),
        ("max_files", limits.max_files as u64),
        ("max_waiting_proposals", limits.max_waiting_proposals as u64),
        ("max_context_bytes", limits.max_context_bytes),
        ("max_search_results", limits.max_search_results as u64),
        ("max_route_results", limits.max_route_results as u64),
        ("mcp_concurrency", limits.mcp_concurrency as u64),
        ("max_response_bytes", limits.max_response_bytes),
        (
            "max_files_per_proposal",
            limits.max_files_per_proposal as u64,
        ),
    ];
    for (name, value) in positive {
        if value == 0 {
            return Err(Error::Config(format!("limits.{name} must be at least 1")));
        }
    }
    if limits.mcp_concurrency > MAX_MCP_CONCURRENCY {
        return Err(Error::Config(format!(
            "limits.mcp_concurrency must be at most {MAX_MCP_CONCURRENCY}"
        )));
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

type Id = (u64, u64);

fn expand_state(state: &str) -> Option<PathBuf> {
    let state = state.trim();
    if let Some(rest) = state.strip_prefix("~/") {
        return Some(home_dir().join(rest));
    }
    if state == "~" {
        return Some(home_dir());
    }
    let path = Path::new(state);
    path.is_absolute().then(|| path.to_path_buf())
}

fn locate_state(state: &str, root: &Path, handle: Option<&Dir>) -> Result<StateLocation> {
    let Some(absolute) = expand_state(state) else {
        let rel = clean_rel(state, "state")?;
        return Ok(StateLocation::Inside(rel));
    };
    if absolute.components().any(|c| {
        matches!(
            c,
            std::path::Component::ParentDir | std::path::Component::CurDir
        )
    }) {
        return Err(Error::Config(format!(
            "state {state} must not contain '.' or '..'"
        )));
    }
    let inside = || {
        Error::Config(format!(
            "state {state} lies inside the context root; write it relative to the context root instead, such as \".crgp\""
        ))
    };
    let root_id = handle.and_then(|d| d.id().ok());
    let resolved = walk_external(&absolute, root, root_id).map_err(|e| match e {
        Walk::Inside => inside(),
        Walk::Loop => Error::Config(format!(
            "state {state} passes through more than {MAX_LINKS} symbolic links"
        )),
        Walk::Other(why) => Error::Config(format!("state {state}: {why}")),
    })?;
    Ok(StateLocation::Outside(resolved))
}

pub const MAX_LINKS: usize = 40;

#[derive(Debug, PartialEq, Eq)]
enum Walk {
    Inside,
    Loop,
    Other(String),
}

fn is_inside(dir: &Path, root: &Path, root_id: Option<Id>) -> bool {
    match root_id {
        Some(id) => dir.ancestors().any(|a| identity(a) == Some(id)),
        None => dir.starts_with(root),
    }
}

fn walk_external(
    absolute: &Path,
    root: &Path,
    root_id: Option<Id>,
) -> std::result::Result<PathBuf, Walk> {
    use std::collections::VecDeque;
    let mut queue: VecDeque<std::ffi::OsString> = absolute
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(n) => Some(n.to_os_string()),
            _ => None,
        })
        .collect();
    let mut current = PathBuf::from("/");
    let mut expansions = 0;
    if is_inside(&current, root, root_id) {
        return Err(Walk::Inside);
    }
    while let Some(part) = queue.pop_front() {
        if part == "." {
            continue;
        }
        if part == ".." {
            current.pop();
            continue;
        }
        let next = current.join(&part);
        if queue.is_empty() {
            if no_follow_identity(&next).is_some_and(|id| Some(id) == root_id) {
                return Err(Walk::Inside);
            }
            return Ok(next);
        }
        match std::fs::symlink_metadata(&next) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let mut out = next;
                for rest in queue {
                    if rest == ".." || rest == "." {
                        return Err(Walk::Other(
                            "a missing folder is followed by '.' or '..'".into(),
                        ));
                    }
                    out.push(rest);
                }
                return Ok(out);
            }
            Err(e) => return Err(Walk::Other(e.to_string())),
            Ok(meta) if meta.file_type().is_symlink() => {
                expansions += 1;
                if expansions > MAX_LINKS {
                    return Err(Walk::Loop);
                }
                let target = std::fs::read_link(&next).map_err(|e| Walk::Other(e.to_string()))?;
                if target.is_absolute() {
                    current = PathBuf::from("/");
                }
                let parts: Vec<std::ffi::OsString> = target
                    .components()
                    .filter_map(|c| match c {
                        std::path::Component::Normal(n) => Some(n.to_os_string()),
                        std::path::Component::ParentDir => Some("..".into()),
                        _ => None,
                    })
                    .collect();
                for p in parts.into_iter().rev() {
                    queue.push_front(p);
                }
            }
            Ok(meta) if meta.is_dir() => {
                current = next;
                if is_inside(&current, root, root_id) {
                    return Err(Walk::Inside);
                }
            }
            Ok(_) => {
                return Err(Walk::Other(format!("{} is not a folder", next.display())));
            }
        }
    }
    Err(Walk::Other("names no folder".into()))
}

fn no_follow_identity(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(path)
        .ok()
        .map(|m| (m.dev(), m.ino()))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lineage {
    pub own: Option<Id>,
    pub ancestors: Vec<Id>,
}

impl Lineage {
    fn contains(&self, id: Id) -> bool {
        self.own == Some(id) || self.ancestors.contains(&id)
    }
}

fn lineage(path: &Path, stop: Option<&Path>) -> Lineage {
    let mut ancestors = Vec::new();
    for ancestor in path.ancestors().skip(1) {
        if let Some(stop) = stop
            && ancestor == stop
        {
            break;
        }
        if let Some(id) = identity(ancestor) {
            ancestors.push(id);
        }
    }
    Lineage {
        own: identity(path),
        ancestors,
    }
}

pub fn overlap(state: &Lineage, root: &Lineage, targets: &[(String, Lineage)]) -> Option<String> {
    if let Some(own) = state.own
        && root.contains(own)
    {
        return Some("is or contains the context root".into());
    }
    for (name, target) in targets {
        let state_under_target = target.own.is_some_and(|t| state.contains(t));
        let target_under_state = state.own.is_some_and(|s| target.contains(s));
        if state_under_target || target_under_state {
            return Some(format!("overlaps the context path {name}"));
        }
    }
    None
}

pub fn resolve(path: &Path, keep_last: bool) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let normal = lexical_path(&absolute);
    let (base, last) = match (keep_last, normal.file_name()) {
        (true, Some(name)) => (
            normal.parent().map(Path::to_path_buf).unwrap_or_default(),
            Some(name.to_os_string()),
        ),
        _ => (normal.clone(), None),
    };
    let mut existing = base.as_path();
    let mut missing: Vec<std::ffi::OsString> = Vec::new();
    let resolved_base = loop {
        if let Ok(real) = std::fs::canonicalize(existing) {
            break real;
        }
        match (existing.file_name(), existing.parent()) {
            (Some(name), Some(parent)) => {
                missing.push(name.to_os_string());
                existing = parent;
            }
            _ => break existing.to_path_buf(),
        }
    };
    let mut out = resolved_base;
    for name in missing.into_iter().rev() {
        out.push(name);
    }
    if let Some(name) = last {
        out.push(name);
    }
    out
}

fn identity(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).ok().map(|m| (m.dev(), m.ino()))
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
            "[limits]\nmcp_concurrency = 65\n",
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
    fn overlap_is_detected_through_resolved_paths_and_identities() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("ops/inner")).unwrap();
        let config = Config {
            state: dir.path().join("ops/inner").to_string_lossy().into_owned(),
            ..Config::default()
        };
        let cwd = std::env::current_dir().unwrap();
        std::env::set_current_dir(dir.path()).unwrap();
        let result = Context::with_config(".", config.clone());
        std::env::set_current_dir(cwd).unwrap();
        assert!(result.is_err());
        let link = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(dir.path().join("ops"), link.path().join("alias")).unwrap();
        let aliased = Config {
            state: link
                .path()
                .join("alias/inner")
                .to_string_lossy()
                .into_owned(),
            ..Config::default()
        };
        assert!(Context::with_config(dir.path(), aliased).is_err());
    }

    #[test]
    fn resolution_follows_links_above_the_last_component_only() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("real")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("real"), dir.path().join("link")).unwrap();
        let real = std::fs::canonicalize(dir.path().join("real")).unwrap();
        assert_eq!(
            resolve(&dir.path().join("link/state"), true),
            real.join("state")
        );
        assert_eq!(
            resolve(&dir.path().join("link/a/b"), true),
            real.join("a/b")
        );
        assert_eq!(
            resolve(&dir.path().join("link"), true),
            std::fs::canonicalize(dir.path()).unwrap().join("link")
        );
    }

    fn lin(own: Option<(u64, u64)>, ancestors: &[(u64, u64)]) -> Lineage {
        Lineage {
            own,
            ancestors: ancestors.to_vec(),
        }
    }

    #[test]
    fn overlap_compares_identities_in_both_directions() {
        let root = lin(Some((1, 1)), &[(1, 0)]);
        let topics = ("Data/Topics".to_string(), lin(Some((1, 3)), &[(1, 2)]));
        let alias_of_data = lin(Some((1, 2)), &[(1, 1), (1, 0)]);
        assert_eq!(
            overlap(&alias_of_data, &root, std::slice::from_ref(&topics)).as_deref(),
            Some("overlaps the context path Data/Topics")
        );
        let under_topics = lin(Some((1, 9)), &[(1, 3), (1, 2), (1, 1), (1, 0)]);
        assert!(overlap(&under_topics, &root, std::slice::from_ref(&topics)).is_some());
        let missing_under_topics = lin(None, &[(1, 3), (1, 2), (1, 1), (1, 0)]);
        assert!(overlap(&missing_under_topics, &root, std::slice::from_ref(&topics)).is_some());
        let is_root = lin(Some((1, 1)), &[(1, 0)]);
        assert_eq!(
            overlap(&is_root, &root, std::slice::from_ref(&topics)).as_deref(),
            Some("is or contains the context root")
        );
        let above_root = lin(Some((1, 0)), &[]);
        assert!(overlap(&above_root, &root, std::slice::from_ref(&topics)).is_some());
        let beside = lin(Some((1, 7)), &[(1, 1), (1, 0)]);
        assert_eq!(overlap(&beside, &root, std::slice::from_ref(&topics)), None);
        let elsewhere = lin(Some((2, 5)), &[(2, 1)]);
        assert_eq!(overlap(&elsewhere, &root, &[topics]), None);
    }

    #[test]
    fn a_case_alias_of_a_scope_ancestor_is_refused_on_case_insensitive_volumes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Probe"), "").unwrap();
        if !dir.path().join("probe").exists() {
            return;
        }
        std::fs::create_dir_all(dir.path().join("Data/Topics")).unwrap();
        let config = Config {
            topics: "Data/Topics".into(),
            projects: "Data/Topics/projects".into(),
            archive: "Data/Topics/archive".into(),
            state: "data".into(),
            ..Config::default()
        };
        assert!(Context::with_config(dir.path(), config).is_err());
    }

    #[test]
    fn a_root_symlink_as_the_final_component_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("real")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("real"), dir.path().join("link")).unwrap();
        let err = Context::open(dir.path().join("link")).unwrap_err();
        assert!(err.to_string().contains("symbolic link"), "{err}");
        assert!(Context::with_config(dir.path().join("link"), Config::default()).is_err());
        assert!(Context::open(dir.path().join("real")).is_ok());
    }

    #[test]
    fn dot_dot_after_a_symlink_follows_the_kernel() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("real/inner")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("real/inner"), dir.path().join("link")).unwrap();
        std::fs::write(dir.path().join("real/crgp.toml"), "index = \"KERNEL.md\"\n").unwrap();
        std::fs::write(dir.path().join("crgp.toml"), "index = \"LEXICAL.md\"\n").unwrap();
        let ctx = Context::open(dir.path().join("link/..")).unwrap();
        assert_eq!(ctx.config.index, "KERNEL.md");
        assert_eq!(
            ctx.resolved_root(),
            std::fs::canonicalize(dir.path().join("real")).unwrap()
        );
        std::fs::create_dir(dir.path().join("real/sub")).unwrap();
        std::fs::write(
            dir.path().join("real/sub/crgp.toml"),
            "index = \"SUB.md\"\n",
        )
        .unwrap();
        let ctx = Context::open(dir.path().join("link/../sub")).unwrap();
        assert_eq!(ctx.config.index, "SUB.md");
    }

    #[test]
    fn state_is_classified_from_the_configured_value() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let inside = |state: &str| {
            let config = Config {
                state: state.into(),
                ..Config::default()
            };
            Context::with_config(root, config)
                .unwrap()
                .state_location()
                .clone()
        };
        assert_eq!(
            inside("cache/state"),
            StateLocation::Inside("cache/state".into())
        );
        let refused = |state: String| {
            let err = Context::with_config(
                root,
                Config {
                    state,
                    ..Config::default()
                },
            )
            .unwrap_err();
            assert!(
                err.to_string().contains("relative to the context root"),
                "{err}"
            );
        };
        refused(root.join("cache/state").to_string_lossy().into_owned());
        std::fs::create_dir_all(root.join("cache/inner")).unwrap();
        let aliases = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(root.join("cache/inner"), aliases.path().join("alias")).unwrap();
        refused(
            aliases
                .path()
                .join("alias/state")
                .to_string_lossy()
                .into_owned(),
        );
        std::os::unix::fs::symlink(root.join("cache"), aliases.path().join("cache")).unwrap();
        refused(
            aliases
                .path()
                .join("cache/inner")
                .to_string_lossy()
                .into_owned(),
        );
        let outside = tempfile::tempdir().unwrap();
        let path = outside.path().join("state").to_string_lossy().into_owned();
        assert!(matches!(inside(&path), StateLocation::Outside(_)));
        let dotted = Config {
            state: format!("{}/../x", root.display()),
            ..Config::default()
        };
        assert!(Context::with_config(root, dotted).is_err());
    }

    #[test]
    fn state_paths_expand() {
        let config = Config {
            state: "/var/lib/crgp".into(),
            ..Config::default()
        };
        let ctx = Context::with_config("/tmp/x", config).unwrap();
        assert!(ctx.state_dir().ends_with("var/lib/crgp"));
        let ctx = Context::with_config("/tmp/x", Config::default()).unwrap();
        assert_eq!(
            ctx.state_dir(),
            resolve(Path::new("/tmp"), false).join("x/.crgp")
        );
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
