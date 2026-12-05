use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use jiff::{ToSpan, ZonedDateTime as Zoned};
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::check::{Report, check_with, secret_pattern};
use crate::config::Context;
use crate::error::{Error, Result, io_at};
use crate::model::walk_scope;
use crate::patch::{FileChange, apply_patch, changes_between, count_lines, make_patch};
use crate::paths::{scoped_rel, writable_target};
use crate::text::code_point;

static ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[0-9]{8}-[0-9]{4}$").expect("id pattern"));

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Proposed,
    Applied,
    Rejected,
    Superseded,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Proposed => "proposed",
            Status::Applied => "applied",
            Status::Rejected => "rejected",
            Status::Superseded => "superseded",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub id: String,
    pub date: String,
    pub host: String,
    pub status: Status,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided: Option<String>,
    pub summary: String,
    pub files: Vec<String>,
    pub patch: String,
    pub covers_until: f64,
    pub added_lines: u64,
    pub removed_lines: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drift: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flags: Option<Vec<String>>,
}

impl Proposal {
    pub fn flags(&self) -> &[String] {
        self.flags.as_deref().unwrap_or(&[])
    }

    pub fn headline(&self) -> &str {
        self.summary.lines().next().unwrap_or("")
    }
}

pub fn timestamp(now: &Zoned) -> String {
    now.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

pub struct Store {
    state: PathBuf,
}

impl Store {
    pub fn new(ctx: &Context) -> Store {
        Store {
            state: ctx.state_dir(),
        }
    }

    pub fn proposals_dir(&self) -> PathBuf {
        self.state.join("proposals")
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.state.join("backups")
    }

    pub fn archive_dir(&self) -> PathBuf {
        self.state.join("archive")
    }

    fn record_path(&self, id: &str) -> Result<PathBuf> {
        if !ID.is_match(id) {
            return Err(Error::Proposal(format!(
                "{id:?} is not a proposal id (YYYYMMDD-HHMM)"
            )));
        }
        Ok(self.proposals_dir().join(format!("{id}.json")))
    }

    pub fn list(&self) -> Result<Vec<Proposal>> {
        let dir = self.proposals_dir();
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(id) = name.strip_suffix(".json")
                && ID.is_match(id)
            {
                out.push(self.load(id)?);
            }
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(out)
    }

    pub fn exists(&self, id: &str) -> bool {
        self.record_path(id).map(|p| p.exists()).unwrap_or(false)
    }

    pub fn load(&self, id: &str) -> Result<Proposal> {
        let path = self.record_path(id)?;
        if !path.is_file() {
            return Err(Error::Proposal(format!("no proposal {id}")));
        }
        let text = std::fs::read_to_string(&path).map_err(io_at(&path))?;
        let proposal: Proposal = serde_json::from_str(&text)
            .map_err(|e| Error::Proposal(format!("{}: {e}", path.display())))?;
        if proposal.id != id {
            return Err(Error::Proposal(format!(
                "{}: records id {} instead of {id}",
                path.display(),
                proposal.id
            )));
        }
        Ok(proposal)
    }

    pub fn save(&self, proposal: &Proposal) -> Result<()> {
        let path = self.record_path(&proposal.id)?;
        let mut text = serde_json::to_string_pretty(proposal)?;
        text.push('\n');
        write_file(&path, &text)
    }

    pub fn patch_text(&self, proposal: &Proposal) -> Result<String> {
        let name = &proposal.patch;
        if name.contains('/') || name.contains('\\') || name.starts_with('.') {
            return Err(Error::Proposal(format!(
                "proposal {} names an unsafe patch file {name:?}",
                proposal.id
            )));
        }
        let path = self.proposals_dir().join(name);
        std::fs::read_to_string(&path).map_err(io_at(&path))
    }

    pub fn summary_text(&self, proposal: &Proposal) -> Option<String> {
        std::fs::read_to_string(self.proposals_dir().join(format!("{}.md", proposal.id))).ok()
    }

    fn archive(&self, proposal: &Proposal) -> Result<()> {
        let dir = self.archive_dir();
        std::fs::create_dir_all(&dir).map_err(io_at(&dir))?;
        for name in [
            format!("{}.json", proposal.id),
            proposal.patch.clone(),
            format!("{}.md", proposal.id),
        ] {
            let from = self.proposals_dir().join(&name);
            if from.is_file() {
                let to = dir.join(&name);
                std::fs::copy(&from, &to).map_err(io_at(&to))?;
            }
        }
        Ok(())
    }
}

fn write_file(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io_at(parent))?;
    }
    let tmp = path.with_extension("crgp-tmp");
    std::fs::write(&tmp, text).map_err(io_at(&tmp))?;
    std::fs::rename(&tmp, path).map_err(io_at(path))
}

pub fn scope_files(ctx: &Context, root: &Path) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for rel in ctx.root_files() {
        let path = root.join(rel);
        if path.is_file() {
            out.insert(rel.to_string(), read_utf8(&path)?);
        }
    }
    for (rel, path) in walk_scope(ctx, root) {
        if path.is_file() {
            out.insert(rel, read_utf8(&path)?);
        }
    }
    Ok(out)
}

fn read_utf8(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).map_err(io_at(path))?;
    String::from_utf8(bytes)
        .map_err(|_| Error::Proposal(format!("{} is not UTF-8 text", path.display())))
}

pub fn with_replacements(
    ctx: &Context,
    replacements: &[(String, String)],
) -> Result<BTreeMap<String, String>> {
    let mut desired = scope_files(ctx, &ctx.root)?;
    for (path, content) in replacements {
        let rel = scoped_rel(ctx, path)?;
        desired.insert(rel, content.clone());
    }
    Ok(desired)
}

pub fn trial_check(
    ctx: &Context,
    files: &BTreeMap<String, String>,
    today: jiff::civil::Date,
) -> Result<Report> {
    let dir = tempfile::Builder::new()
        .prefix("crgp-trial-")
        .tempdir()
        .map_err(io_at(Path::new("temporary directory")))?;
    for (rel, text) in files {
        let path = dir.path().join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(io_at(parent))?;
        }
        std::fs::write(&path, text).map_err(io_at(&path))?;
    }
    let mut config = ctx.config.clone();
    config.state = ctx.state_dir().to_string_lossy().into_owned();
    let trial = Context::with_config(dir.path(), config)?;
    check_with(&trial, today, Some(&ctx.root))
}

#[derive(Debug, Clone)]
pub struct Proposed {
    pub proposal: Proposal,
    pub check: Report,
    pub patch: String,
}

pub fn propose(
    ctx: &Context,
    desired: &BTreeMap<String, String>,
    summary: Option<&str>,
    now: &Zoned,
) -> Result<Proposed> {
    for rel in desired.keys() {
        scoped_rel(ctx, rel)?;
    }
    let current = scope_files(ctx, &ctx.root)?;
    let changes = changes_between(&current, desired);
    if changes.is_empty() {
        return Err(Error::Proposal(
            "no changes: the working copy matches the context".into(),
        ));
    }
    let patch = make_patch(&changes)?;
    let counts = count_lines(&patch)?;
    let report = trial_check(ctx, desired, now.date())?;
    let store = Store::new(ctx);
    let mut flags = text_flags(ctx, &changes);
    let deleted: Vec<&str> = changes
        .iter()
        .filter(|c| c.is_delete())
        .map(|c| c.path.as_str())
        .collect();
    if !deleted.is_empty() {
        flags.push(format!("deletes {}", deleted.join(", ")));
    }
    if !report.ok() {
        flags.push(format!(
            "fails check with {} error(s): review will refuse it",
            report.errors.len()
        ));
    }
    if store.list()?.iter().any(|p| p.status == Status::Proposed) {
        flags.push("another proposal is already waiting for review".into());
    }
    let id = next_id(&store, now);
    let files: Vec<String> = changes.iter().map(|c| c.path.clone()).collect();
    let summary = match summary.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => s.to_string(),
        None => default_summary(&changes),
    };
    let proposal = Proposal {
        id: id.clone(),
        date: timestamp(now),
        host: gethostname::gethostname().to_string_lossy().into_owned(),
        status: Status::Proposed,
        decided: None,
        summary,
        files,
        patch: format!("{id}.patch"),
        covers_until: 0.0,
        added_lines: counts.added,
        removed_lines: counts.removed,
        notes: None,
        drift: None,
        flags: Some(flags),
    };
    let dir = store.proposals_dir();
    write_file(&dir.join(&proposal.patch), &patch)?;
    write_file(
        &dir.join(format!("{id}.md")),
        &summary_markdown(&proposal, &report),
    )?;
    store.save(&proposal)?;
    Ok(Proposed {
        proposal,
        check: report,
        patch,
    })
}

fn next_id(store: &Store, now: &Zoned) -> String {
    let mut at = now.clone();
    loop {
        let id = at.strftime("%Y%m%d-%H%M").to_string();
        if !store.exists(&id) {
            return id;
        }
        at = at.checked_add(1.minute()).unwrap_or_else(|_| at.clone());
    }
}

fn default_summary(changes: &[FileChange]) -> String {
    let describe = |c: &FileChange| {
        let verb = if c.is_create() {
            "add"
        } else if c.is_delete() {
            "remove"
        } else {
            "update"
        };
        format!("{verb} {}", c.path)
    };
    let parts: Vec<String> = changes.iter().map(describe).collect();
    let mut s = parts.join("; ");
    if let Some(first) = s.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    s.push('.');
    s
}

fn added_lines(change: &FileChange) -> Vec<String> {
    let before: Vec<&str> = change
        .before
        .as_deref()
        .map(|t| t.lines().collect())
        .unwrap_or_default();
    change
        .after
        .as_deref()
        .map(|t| {
            t.lines()
                .filter(|l| !before.contains(l))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn text_flags(ctx: &Context, changes: &[FileChange]) -> Vec<String> {
    let mut flags = Vec::new();
    let mut banned: Vec<char> = Vec::new();
    let mut secret = false;
    for change in changes {
        for line in added_lines(change) {
            for c in line.chars().filter(|c| ctx.banned_chars().contains(c)) {
                if !banned.contains(&c) {
                    banned.push(c);
                }
            }
            secret |= secret_pattern().is_match(&line);
        }
    }
    if !banned.is_empty() {
        banned.sort_unstable();
        let points: Vec<String> = banned.into_iter().map(code_point).collect();
        flags.push(format!("adds a banned character ({})", points.join(", ")));
    }
    if secret {
        flags.push("may contain a secret value: check before applying".into());
    }
    flags
}

fn summary_markdown(proposal: &Proposal, report: &Report) -> String {
    let mut s = format!(
        "# Proposal {}\n\n{}\n\n## Files\n\n",
        proposal.id, proposal.summary
    );
    for f in &proposal.files {
        s.push_str(&format!("* `{f}`\n"));
    }
    s.push_str(&format!(
        "\nLines added: {}. Lines removed: {}.\n",
        proposal.added_lines, proposal.removed_lines
    ));
    if !proposal.flags().is_empty() {
        s.push_str("\n## Flags\n\n");
        for f in proposal.flags() {
            s.push_str(&format!("* {f}\n"));
        }
    }
    if !report.errors.is_empty() {
        s.push_str("\n## Check errors in the result\n\n");
        for e in &report.errors {
            s.push_str(&format!("* {e}\n"));
        }
    }
    s
}

fn current_changes(ctx: &Context, store: &Store, proposal: &Proposal) -> Result<Vec<FileChange>> {
    let patch = store.patch_text(proposal)?;
    let current = scope_files(ctx, &ctx.root)?;
    let changes = apply_patch(&patch, |p| current.get(p).cloned())?;
    for c in &changes {
        scoped_rel(ctx, &c.path)?;
    }
    Ok(changes)
}

#[derive(Debug, Clone)]
pub struct Applied {
    pub proposal: Proposal,
    pub backup: Option<PathBuf>,
    pub changes: Vec<FileChange>,
}

pub fn apply(ctx: &Context, id: &str, now: &Zoned) -> Result<Applied> {
    let store = Store::new(ctx);
    let mut proposal = store.load(id)?;
    if proposal.status != Status::Proposed {
        return Err(Error::Refused(format!(
            "proposal {id} is {}; only a proposed change can be applied",
            proposal.status.as_str()
        )));
    }
    let changes = current_changes(ctx, &store, &proposal).map_err(|e| {
        Error::Refused(format!(
            "the patch for {id} no longer applies cleanly ({e}); reject it and propose again"
        ))
    })?;
    let mut trial = scope_files(ctx, &ctx.root)?;
    for c in &changes {
        match &c.after {
            Some(text) => trial.insert(c.path.clone(), text.clone()),
            None => trial.remove(&c.path),
        };
    }
    let report = trial_check(ctx, &trial, now.date())?;
    if !report.ok() {
        return Err(Error::Refused(format!(
            "the patched context fails check; not applying {id}:\n{}",
            report
                .errors
                .iter()
                .map(|e| format!("error    {e}"))
                .collect::<Vec<_>>()
                .join("\n")
        )));
    }
    let targets: Vec<PathBuf> = changes
        .iter()
        .map(|c| writable_target(ctx, &c.path))
        .collect::<Result<_>>()?;
    let backup = if changes.iter().any(|c| c.before.is_some()) {
        let dir = store
            .backups_dir()
            .join(format!("{id}-{}", now.strftime("%Y%m%d-%H%M%S")));
        for c in changes.iter().filter(|c| c.before.is_some()) {
            let from = ctx.root.join(&c.path);
            let to = dir.join(&c.path);
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent).map_err(io_at(parent))?;
            }
            std::fs::copy(&from, &to).map_err(io_at(&to))?;
        }
        Some(dir)
    } else {
        None
    };
    for (c, target) in changes.iter().zip(&targets) {
        match &c.after {
            Some(text) => write_file(target, text)?,
            None => std::fs::remove_file(target).map_err(io_at(target))?,
        }
    }
    proposal.status = Status::Applied;
    proposal.decided = Some(timestamp(now));
    store.save(&proposal)?;
    store.archive(&proposal)?;
    Ok(Applied {
        proposal,
        backup,
        changes,
    })
}

pub fn reject(ctx: &Context, id: &str, now: &Zoned) -> Result<Proposal> {
    let store = Store::new(ctx);
    let mut proposal = store.load(id)?;
    if proposal.status != Status::Proposed {
        return Err(Error::Refused(format!(
            "proposal {id} is {}; only a proposed change can be rejected",
            proposal.status.as_str()
        )));
    }
    proposal.status = Status::Rejected;
    proposal.decided = Some(timestamp(now));
    store.save(&proposal)?;
    store.archive(&proposal)?;
    Ok(proposal)
}

fn waited_seconds(proposal: &Proposal, now: &Zoned) -> Option<i64> {
    let made: jiff::Timestamp = proposal.date.parse().ok()?;
    Some(now.timestamp().as_second() - made.as_second())
}

pub fn age_days(proposal: &Proposal, now: &Zoned) -> Option<i64> {
    waited_seconds(proposal, now).map(|s| s.div_euclid(86_400))
}

pub fn is_stalled(ctx: &Context, proposal: &Proposal, now: &Zoned) -> bool {
    proposal.status == Status::Proposed
        && waited_seconds(proposal, now).is_some_and(|s| s > ctx.config.limits.stall_days * 86_400)
}

pub fn supersede_stalled(ctx: &Context, now: &Zoned) -> Result<Vec<String>> {
    let store = Store::new(ctx);
    let mut retired = Vec::new();
    for mut proposal in store.list()? {
        if !is_stalled(ctx, &proposal, now) {
            continue;
        }
        if current_changes(ctx, &store, &proposal).is_ok() {
            continue;
        }
        proposal.status = Status::Superseded;
        proposal.decided = Some(timestamp(now));
        store.save(&proposal)?;
        retired.push(proposal.id.clone());
    }
    Ok(retired)
}
