use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use jiff::{ToSpan, ZonedDateTime as Zoned};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::check::{Report, check_snapshot, overlay_exists, secret_pattern};
use crate::config::Context;
use crate::error::{Error, Result};
use crate::fsx::{self, Dir, EntryKind, Lock, ReadError};
use crate::patch::{FileChange, apply_patch, changes_between, count_lines, make_patch};
use crate::paths::{case_collision, scoped_rel};
use crate::snapshot::{Snapshot, open_root};
use crate::text::code_point;

static ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[0-9]{8}-[0-9]{4}$").expect("id pattern"));

const RECORD_LIMIT: u64 = 1_048_576;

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

pub fn sha256(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn io_err(path: &Path, source: io::Error) -> Error {
    Error::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn read_err(path: &Path, e: ReadError) -> Error {
    match e {
        ReadError::Io(source) => io_err(path, source),
        other => Error::Proposal(format!("{}: {other}", path.display())),
    }
}

pub struct State {
    dir: Dir,
    path: PathBuf,
}

impl State {
    pub fn open(ctx: &Context, create: bool) -> Result<Option<State>> {
        let path = ctx.state_dir();
        let opened = match ctx.state_rel().filter(|r| !r.is_empty()) {
            Some(rel) => open_root(ctx)?.sub_path(&rel, create),
            None => Dir::open_absolute(&path, create),
        };
        match opened {
            Ok(dir) => Ok(Some(State { dir, path })),
            Err(e) if e.kind() == io::ErrorKind::NotFound && !create => Ok(None),
            Err(e) => Err(Error::Refused(format!(
                "state folder {}: {e}",
                path.display()
            ))),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn sub(&self, name: &str, create: bool) -> Result<Option<Dir>> {
        let result = if create {
            self.dir.create_dir(name, fsx::private_dir_mode())
        } else {
            self.dir.sub(name)
        };
        match result {
            Ok(dir) => Ok(Some(dir)),
            Err(e) if e.kind() == io::ErrorKind::NotFound && !create => Ok(None),
            Err(e) => Err(io_err(&self.path.join(name), e)),
        }
    }

    pub fn lock(&self) -> Result<Lock> {
        self.dir
            .lock("lock")
            .map_err(|e| io_err(&self.path.join("lock"), e))
    }

    pub fn proposals_dir(&self) -> PathBuf {
        self.path.join("proposals")
    }

    fn journal_entries(&self) -> Result<Vec<String>> {
        match self.sub("journal", false)? {
            Some(dir) => Ok(dir
                .entries()
                .map_err(|e| io_err(&self.path.join("journal"), e))?
                .into_iter()
                .map(|e| e.name)
                .collect()),
            None => Ok(Vec::new()),
        }
    }
}

fn check_id(id: &str) -> Result<()> {
    if ID.is_match(id) {
        Ok(())
    } else {
        Err(Error::Proposal(format!(
            "{id:?} is not a proposal id (YYYYMMDD-HHMM)"
        )))
    }
}

fn proposal_dir(state: &State, id: &str) -> Result<Dir> {
    check_id(id)?;
    let proposals = state
        .sub("proposals", false)?
        .ok_or_else(|| Error::Proposal(format!("no proposal {id}")))?;
    proposals.sub(id).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            Error::Proposal(format!("no proposal {id}"))
        } else {
            io_err(&state.proposals_dir().join(id), e)
        }
    })
}

fn read_in(dir: &Dir, base: &Path, name: &str, limit: u64) -> Result<String> {
    let bytes = dir
        .read_file(name, limit)
        .map_err(|e| read_err(&base.join(name), e))?;
    String::from_utf8(bytes)
        .map_err(|_| Error::Proposal(format!("{} is not UTF-8", base.join(name).display())))
}

fn load_from(state: &State, id: &str) -> Result<Proposal> {
    let dir = proposal_dir(state, id)?;
    let base = state.proposals_dir().join(id);
    let text = read_in(&dir, &base, &format!("{id}.json"), RECORD_LIMIT)?;
    let proposal: Proposal = serde_json::from_str(&text)
        .map_err(|e| Error::Proposal(format!("{}: {e}", base.display())))?;
    if proposal.id != id {
        return Err(Error::Proposal(format!(
            "{}: records id {} instead of {id}",
            base.display(),
            proposal.id
        )));
    }
    Ok(proposal)
}

fn list_from(state: &State) -> Result<Vec<Proposal>> {
    let Some(proposals) = state.sub("proposals", false)? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for entry in proposals
        .entries()
        .map_err(|e| io_err(&state.proposals_dir(), e))?
    {
        if entry.kind != EntryKind::Dir || !ID.is_match(&entry.name) {
            continue;
        }
        match load_from(state, &entry.name) {
            Ok(p) => out.push(p),
            Err(Error::Proposal(msg)) if msg.contains("does not exist") => {}
            Err(e) => return Err(e),
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

fn save_record(state: &State, proposal: &Proposal) -> Result<()> {
    let dir = proposal_dir(state, &proposal.id)?;
    let mut text = serde_json::to_string_pretty(proposal)?;
    text.push('\n');
    dir.write_atomic(&format!("{}.json", proposal.id), text.as_bytes())
        .map_err(|e| io_err(&state.proposals_dir().join(&proposal.id), e))
}

fn patch_limit(ctx: &Context) -> u64 {
    ctx.config
        .limits
        .max_amendment_bytes
        .saturating_mul(4)
        .max(RECORD_LIMIT)
}

pub struct Store<'a> {
    ctx: &'a Context,
}

impl<'a> Store<'a> {
    pub fn new(ctx: &'a Context) -> Store<'a> {
        Store { ctx }
    }

    pub fn proposals_dir(&self) -> PathBuf {
        self.ctx.state_dir().join("proposals")
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.ctx.state_dir().join("backups")
    }

    pub fn archive_dir(&self) -> PathBuf {
        self.ctx.state_dir().join("archive")
    }

    pub fn list(&self) -> Result<Vec<Proposal>> {
        match State::open(self.ctx, false)? {
            Some(state) => list_from(&state),
            None => Ok(Vec::new()),
        }
    }

    pub fn load(&self, id: &str) -> Result<Proposal> {
        check_id(id)?;
        let state = State::open(self.ctx, false)?
            .ok_or_else(|| Error::Proposal(format!("no proposal {id}")))?;
        load_from(&state, id)
    }

    pub fn save(&self, proposal: &Proposal) -> Result<()> {
        let state = State::open(self.ctx, false)?
            .ok_or_else(|| Error::Proposal(format!("no proposal {}", proposal.id)))?;
        save_record(&state, proposal)
    }

    pub fn patch_text(&self, proposal: &Proposal) -> Result<String> {
        let state = State::open(self.ctx, false)?
            .ok_or_else(|| Error::Proposal(format!("no proposal {}", proposal.id)))?;
        read_patch(self.ctx, &state, proposal)
    }

    pub fn summary_text(&self, proposal: &Proposal) -> Option<String> {
        let state = State::open(self.ctx, false).ok()??;
        let dir = proposal_dir(&state, &proposal.id).ok()?;
        read_in(
            &dir,
            &state.proposals_dir().join(&proposal.id),
            &format!("{}.md", proposal.id),
            patch_limit(self.ctx),
        )
        .ok()
    }
}

fn read_patch(ctx: &Context, state: &State, proposal: &Proposal) -> Result<String> {
    let name = &proposal.patch;
    if name != &format!("{}.patch", proposal.id) {
        return Err(Error::Proposal(format!(
            "proposal {} names an unexpected patch file {name:?}",
            proposal.id
        )));
    }
    let dir = proposal_dir(state, &proposal.id)?;
    read_in(
        &dir,
        &state.proposals_dir().join(&proposal.id),
        name,
        patch_limit(ctx),
    )
}

fn read_bases(state: &State, id: &str) -> Result<BTreeMap<String, Option<String>>> {
    let dir = proposal_dir(state, id)?;
    let text = read_in(
        &dir,
        &state.proposals_dir().join(id),
        &format!("{id}.bases.json"),
        RECORD_LIMIT,
    )?;
    serde_json::from_str(&text).map_err(|e| Error::Proposal(format!("{id}.bases.json: {e}")))
}

fn archive(state: &State, proposal: &Proposal) -> Result<()> {
    let source = proposal_dir(state, &proposal.id)?;
    let archive = state
        .sub("archive", true)?
        .ok_or_else(|| Error::Proposal("archive folder missing".into()))?;
    let target = archive
        .create_dir(&proposal.id, fsx::private_dir_mode())
        .map_err(|e| io_err(&state.path.join("archive"), e))?;
    let base = state.proposals_dir().join(&proposal.id);
    for entry in source.entries().map_err(|e| io_err(&base, e))? {
        if entry.kind != EntryKind::File {
            continue;
        }
        let bytes = source
            .read_file(&entry.name, u64::MAX)
            .map_err(|e| read_err(&base.join(&entry.name), e))?;
        target
            .write_atomic(&entry.name, &bytes)
            .map_err(|e| io_err(&state.path.join("archive"), e))?;
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct Proposed {
    pub proposal: Proposal,
    pub check: Report,
    pub patch: String,
}

pub fn propose_from_dir(
    ctx: &Context,
    dir: &Path,
    summary: Option<&str>,
    now: &Zoned,
) -> Result<Proposed> {
    let root = open_root(ctx)?;
    let snap = Snapshot::take_from(ctx, &root)?;
    let work = Snapshot::take_at(ctx, dir)?;
    if let Some((rel, problem)) = work.problems().first() {
        return Err(Error::Proposal(format!("working copy: {rel} {problem}")));
    }
    let changes = changes_between(&snap.texts(), &work.texts());
    publish(ctx, &root, &snap, changes, summary, now)
}

pub fn propose_replacements(
    ctx: &Context,
    replacements: &[(String, String)],
    summary: Option<&str>,
    now: &Zoned,
) -> Result<Proposed> {
    let root = open_root(ctx)?;
    let snap = Snapshot::take_from(ctx, &root)?;
    let mut changes: Vec<FileChange> = Vec::new();
    for (path, content) in replacements {
        let rel = scoped_rel(ctx, path)?;
        if changes.iter().any(|c| c.path == rel) {
            return Err(Error::Proposal(format!("{rel} is given more than once")));
        }
        let before = snap.text(&rel).map(str::to_string);
        if before.is_none()
            && let Some(entry) = snap.entries.iter().find(|e| e.rel == rel)
            && let Err(problem) = &entry.content
        {
            return Err(Error::Proposal(format!(
                "{rel} cannot be replaced: it {problem}"
            )));
        }
        if before.as_deref() == Some(content.as_str()) {
            continue;
        }
        changes.push(FileChange {
            path: rel,
            before,
            after: Some(content.clone()),
        });
    }
    changes.sort_by(|a, b| a.path.cmp(&b.path));
    publish(ctx, &root, &snap, changes, summary, now)
}

fn check_sizes(ctx: &Context, changes: &[FileChange]) -> Result<()> {
    let limits = &ctx.config.limits;
    let mut total: u64 = 0;
    for c in changes {
        let size = c.after.as_ref().map(|t| t.len() as u64).unwrap_or(0);
        if size > limits.max_file_bytes {
            return Err(Error::Refused(format!(
                "{} is {size} bytes, over the {} byte file limit",
                c.path, limits.max_file_bytes
            )));
        }
        total = total.saturating_add(size);
    }
    if total > limits.max_amendment_bytes {
        return Err(Error::Refused(format!(
            "the amendment is {total} bytes, over the {} byte limit",
            limits.max_amendment_bytes
        )));
    }
    Ok(())
}

fn check_collisions(root: &Dir, snap: &Snapshot, changes: &[FileChange]) -> Result<()> {
    for c in changes.iter().filter(|c| c.is_create()) {
        if snap.contains(&c.path) || fsx::kind_rel(root, &c.path).is_some() {
            return Err(Error::Conflict(format!(
                "{} already exists in the context but is not a readable context file",
                c.path
            )));
        }
        if let Some(other) = case_collision(snap.entries.iter().map(|e| e.rel.as_str()), &c.path) {
            return Err(Error::Conflict(format!(
                "{} differs only in case from the existing {other}",
                c.path
            )));
        }
        let (parents, name) = fsx::split(&c.path);
        if let Ok(dir) = root.sub_path(&parents.join("/"), false) {
            let names = dir.entries().map_err(|e| io_err(Path::new(&c.path), e))?;
            if let Some(other) = case_collision(names.iter().map(|e| e.name.as_str()), name) {
                return Err(Error::Conflict(format!(
                    "{} differs only in case from the existing {other}",
                    c.path
                )));
            }
        }
    }
    Ok(())
}

fn trial(
    ctx: &Context,
    root: &Dir,
    snap: &Snapshot,
    changes: &[FileChange],
    now: &Zoned,
) -> Report {
    let after = snap.with_changes(ctx, changes);
    let real = |rel: &str| fsx::kind_rel(root, rel).is_some();
    let exists = overlay_exists(ctx, &after, &real);
    check_snapshot(ctx, &after, now.date(), &exists)
}

fn publish(
    ctx: &Context,
    root: &Dir,
    snap: &Snapshot,
    changes: Vec<FileChange>,
    summary: Option<&str>,
    now: &Zoned,
) -> Result<Proposed> {
    if changes.is_empty() {
        return Err(Error::Proposal(
            "no changes: the proposed files match the context".into(),
        ));
    }
    for c in &changes {
        scoped_rel(ctx, &c.path)?;
    }
    check_sizes(ctx, &changes)?;
    check_collisions(root, snap, &changes)?;
    let patch = make_patch(&changes)?;
    let counts = count_lines(&patch)?;
    let report = trial(ctx, root, snap, &changes, now);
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
    let bases: BTreeMap<String, Option<String>> = changes
        .iter()
        .map(|c| (c.path.clone(), c.before.as_deref().map(sha256)))
        .collect();
    let summary = match summary.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => s.to_string(),
        None => default_summary(&changes),
    };
    let state = State::open(ctx, true)?.ok_or_else(|| Error::Proposal("no state folder".into()))?;
    let _lock = state.lock()?;
    let existing = list_from(&state)?;
    let waiting = existing
        .iter()
        .filter(|p| p.status == Status::Proposed)
        .count();
    if waiting >= ctx.config.limits.max_waiting_proposals {
        return Err(Error::Refused(format!(
            "{waiting} proposals are already waiting (limit {}); a steward must decide some first",
            ctx.config.limits.max_waiting_proposals
        )));
    }
    if waiting > 0 {
        flags.push("another proposal is already waiting for review".into());
    }
    let mut proposal = Proposal {
        id: String::new(),
        date: timestamp(now),
        host: gethostname::gethostname().to_string_lossy().into_owned(),
        status: Status::Proposed,
        decided: None,
        summary,
        files: changes.iter().map(|c| c.path.clone()).collect(),
        patch: String::new(),
        covers_until: 0.0,
        added_lines: counts.added,
        removed_lines: counts.removed,
        notes: None,
        drift: None,
        flags: Some(flags),
    };
    let proposals = state
        .sub("proposals", true)?
        .ok_or_else(|| Error::Proposal("proposals folder missing".into()))?;
    let id = reserve_id(&proposals, &state, now)?;
    proposal.id = id.clone();
    proposal.patch = format!("{id}.patch");
    let mut record = serde_json::to_string_pretty(&proposal)?;
    record.push('\n');
    let mut bases_text = serde_json::to_string_pretty(&bases)?;
    bases_text.push('\n');
    let files = [
        (format!("{id}.patch"), patch.clone()),
        (format!("{id}.md"), summary_markdown(&proposal, &report)),
        (format!("{id}.bases.json"), bases_text),
        (format!("{id}.json"), record),
    ];
    if let Err(e) = stage_and_publish(&proposals, &id, &files) {
        let _ = proposals.remove_tree(&id);
        return Err(io_err(&state.proposals_dir(), e));
    }
    Ok(Proposed {
        proposal,
        check: report,
        patch,
    })
}

fn reserve_id(proposals: &Dir, state: &State, now: &Zoned) -> Result<String> {
    let mut at = now.clone();
    for _ in 0..100_000 {
        let id = at.strftime("%Y%m%d-%H%M").to_string();
        if proposals
            .mkdir_exclusive(&id, fsx::private_dir_mode())
            .map_err(|e| io_err(&state.proposals_dir(), e))?
        {
            return Ok(id);
        }
        at = at
            .checked_add(1.minute())
            .map_err(|e| Error::Proposal(e.to_string()))?;
    }
    Err(Error::Proposal("could not reserve a proposal id".into()))
}

fn stage_and_publish(proposals: &Dir, id: &str, files: &[(String, String)]) -> io::Result<()> {
    let stage_name = loop {
        let name = format!(".stage-{}", fsx::random_suffix());
        if proposals.mkdir_exclusive(&name, fsx::private_dir_mode())? {
            break name;
        }
    };
    let result = (|| {
        let stage = proposals.sub(&stage_name)?;
        for (name, text) in files {
            stage.write_new(name, text.as_bytes())?;
        }
        stage.sync()?;
        proposals.rename(&stage_name, id)?;
        proposals.sync()
    })();
    if result.is_err() {
        let _ = proposals.remove_tree(&stage_name);
    }
    result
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
    let mut control = false;
    for change in changes {
        for line in added_lines(change) {
            for c in line.chars() {
                if ctx.banned_chars().contains(&c) && !banned.contains(&c) {
                    banned.push(c);
                }
                control |= crate::text::is_unsafe_control(c);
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
    if control {
        flags.push("adds terminal control characters".into());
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

fn evaluate(
    ctx: &Context,
    state: &State,
    root: &Dir,
    snap: &Snapshot,
    proposal: &Proposal,
) -> Result<Vec<FileChange>> {
    let bases = read_bases(state, &proposal.id)?;
    for (path, hash) in &bases {
        scoped_rel(ctx, path)?;
        match (hash, snap.text(path)) {
            (None, None) if !snap.contains(path) && fsx::kind_rel(root, path).is_none() => {}
            (None, _) => {
                return Err(Error::Conflict(format!(
                    "{path} now exists, but the proposal creates it"
                )));
            }
            (Some(h), Some(text)) if &sha256(text) == h => {}
            (Some(_), _) => {
                return Err(Error::Conflict(format!(
                    "{path} has changed since the proposal was made"
                )));
            }
        }
    }
    let patch = read_patch(ctx, state, proposal)?;
    let changes = apply_patch(&patch, |p| snap.text(p).map(str::to_string))?;
    let touched: Vec<&str> = changes.iter().map(|c| c.path.as_str()).collect();
    let based: Vec<&str> = bases.keys().map(String::as_str).collect();
    let mut sorted = touched.clone();
    sorted.sort_unstable();
    if sorted != based {
        return Err(Error::Proposal(format!(
            "proposal {} touches files its recorded base does not cover",
            proposal.id
        )));
    }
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
    apply_with_hook(ctx, id, now, &mut |_, _| Ok(()))
}

struct Staged {
    dir: Dir,
    name: String,
    staged: Option<String>,
}

pub fn apply_with_hook(
    ctx: &Context,
    id: &str,
    now: &Zoned,
    before_commit: &mut dyn FnMut(usize, &str) -> io::Result<()>,
) -> Result<Applied> {
    check_id(id)?;
    let state =
        State::open(ctx, false)?.ok_or_else(|| Error::Proposal(format!("no proposal {id}")))?;
    let _lock = state.lock()?;
    refuse_if_journal(&state)?;
    let mut proposal = load_from(&state, id)?;
    if proposal.status != Status::Proposed {
        return Err(Error::Refused(format!(
            "proposal {id} is {}; only a proposed change can be applied",
            proposal.status.as_str()
        )));
    }
    let root = open_root(ctx)?;
    let snap = Snapshot::take_from(ctx, &root)?;
    let changes = match evaluate(ctx, &state, &root, &snap, &proposal) {
        Ok(c) => c,
        Err(Error::Conflict(msg)) => {
            return Err(Error::Refused(format!(
                "the patch for {id} no longer applies cleanly ({msg}); reject it and propose again"
            )));
        }
        Err(e) => return Err(e),
    };
    check_collisions(&root, &snap, &changes).map_err(|e| Error::Refused(e.to_string()))?;
    let report = trial(ctx, &root, &snap, &changes, now);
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

    let stamp = now.strftime("%Y%m%d-%H%M%S").to_string();
    let backup_name = format!("{id}-{stamp}-{}", &fsx::random_suffix()[..6]);
    let backup_path = state.path.join("backups").join(&backup_name);
    let needs_backup = changes.iter().any(|c| c.before.is_some());
    if needs_backup {
        let backups = state
            .sub("backups", true)?
            .ok_or_else(|| Error::Proposal("backups folder missing".into()))?;
        let dir = backups
            .create_dir(&backup_name, fsx::private_dir_mode())
            .map_err(|e| io_err(&backup_path, e))?;
        for c in changes.iter().filter(|c| c.before.is_some()) {
            let (parent, name) =
                fsx::parent_of(&dir, &c.path, true).map_err(|e| io_err(&backup_path, e))?;
            parent
                .write_new(&name, c.before.as_deref().unwrap_or("").as_bytes())
                .map_err(|e| io_err(&backup_path.join(&c.path), e))?;
        }
    }

    let journal = state
        .sub("journal", true)?
        .ok_or_else(|| Error::Proposal("journal folder missing".into()))?;
    let journal_name = format!("{id}.json");
    let journal_text = serde_json::to_string_pretty(&serde_json::json!({
        "proposal": id,
        "backup": needs_backup.then(|| backup_path.to_string_lossy().into_owned()),
        "changes": changes.iter().map(|c| serde_json::json!({
            "path": c.path,
            "existed_before": c.before.is_some(),
            "exists_after": c.after.is_some(),
        })).collect::<Vec<_>>(),
    }))?;
    journal
        .write_atomic(&journal_name, journal_text.as_bytes())
        .map_err(|e| io_err(&state.path.join("journal"), e))?;

    let mut staged: Vec<Staged> = Vec::new();
    for c in &changes {
        let step = (|| -> io::Result<Staged> {
            let (dir, name) = fsx::parent_of(&root, &c.path, c.after.is_some())?;
            match dir.kind(&name)? {
                None | Some(EntryKind::File) => {}
                Some(EntryKind::Symlink) => {
                    return Err(io::Error::other(format!("{} is a symbolic link", c.path)));
                }
                Some(_) => {
                    return Err(io::Error::other(format!(
                        "{} is not a regular file",
                        c.path
                    )));
                }
            }
            let staged = match &c.after {
                Some(text) => Some(dir.stage(text.as_bytes())?),
                None => None,
            };
            Ok(Staged { dir, name, staged })
        })();
        match step {
            Ok(s) => staged.push(s),
            Err(e) => {
                discard(&staged);
                let _ = journal.remove_file(&journal_name);
                return Err(Error::Refused(format!(
                    "could not stage {}: {e}; nothing was changed",
                    c.path
                )));
            }
        }
    }

    let mut committed = 0;
    let mut failure: Option<(String, io::Error)> = None;
    for (i, (c, s)) in changes.iter().zip(&staged).enumerate() {
        let result = before_commit(i, &c.path).and_then(|()| {
            match &s.staged {
                Some(tmp) => s.dir.rename(tmp, &s.name)?,
                None => s.dir.remove_file(&s.name)?,
            }
            s.dir.sync()
        });
        match result {
            Ok(()) => committed += 1,
            Err(e) => {
                failure = Some((c.path.clone(), e));
                break;
            }
        }
    }
    if let Some((path, e)) = failure {
        discard(&staged[committed..]);
        let mut rollback_errors = Vec::new();
        for (c, s) in changes[..committed].iter().zip(&staged).rev() {
            let undone = match &c.before {
                Some(text) => s.dir.write_atomic(&s.name, text.as_bytes()),
                None => s.dir.remove_file(&s.name),
            };
            if let Err(err) = undone {
                rollback_errors.push(format!("{}: {err}", c.path));
            }
        }
        if rollback_errors.is_empty() {
            let _ = journal.remove_file(&journal_name);
            return Err(Error::Refused(format!(
                "applying {id} failed at {path} ({e}); every change was rolled back"
            )));
        }
        return Err(Error::Refused(format!(
            "applying {id} failed at {path} ({e}) and the rollback also failed ({}); restore from {} using the journal at {}",
            rollback_errors.join("; "),
            backup_path.display(),
            state.path.join("journal").join(&journal_name).display()
        )));
    }

    proposal.status = Status::Applied;
    proposal.decided = Some(timestamp(now));
    save_record(&state, &proposal)?;
    archive(&state, &proposal)?;
    journal
        .remove_file(&journal_name)
        .map_err(|e| io_err(&state.path.join("journal"), e))?;
    Ok(Applied {
        proposal,
        backup: needs_backup.then_some(backup_path),
        changes,
    })
}

fn discard(staged: &[Staged]) {
    for s in staged {
        if let Some(tmp) = &s.staged {
            let _ = s.dir.remove_file(tmp);
        }
    }
}

fn refuse_if_journal(state: &State) -> Result<()> {
    let pending = state.journal_entries()?;
    if pending.is_empty() {
        return Ok(());
    }
    Err(Error::Refused(format!(
        "an interrupted apply left a journal in {} ({}); restore the files from the backups it names, then remove it",
        state.path.join("journal").display(),
        pending.join(", ")
    )))
}

pub fn reject(ctx: &Context, id: &str, now: &Zoned) -> Result<Proposal> {
    check_id(id)?;
    let state =
        State::open(ctx, false)?.ok_or_else(|| Error::Proposal(format!("no proposal {id}")))?;
    let _lock = state.lock()?;
    let mut proposal = load_from(&state, id)?;
    if proposal.status != Status::Proposed {
        return Err(Error::Refused(format!(
            "proposal {id} is {}; only a proposed change can be rejected",
            proposal.status.as_str()
        )));
    }
    proposal.status = Status::Rejected;
    proposal.decided = Some(timestamp(now));
    save_record(&state, &proposal)?;
    archive(&state, &proposal)?;
    Ok(proposal)
}

fn waited_seconds(proposal: &Proposal, now: &Zoned) -> Option<i64> {
    let made: jiff::Timestamp = proposal.date.parse().ok()?;
    now.timestamp().as_second().checked_sub(made.as_second())
}

pub fn age_days(proposal: &Proposal, now: &Zoned) -> Option<i64> {
    waited_seconds(proposal, now).map(|s| s.div_euclid(86_400))
}

pub fn is_stalled(ctx: &Context, proposal: &Proposal, now: &Zoned) -> bool {
    let limit = ctx.config.limits.stall_days.saturating_mul(86_400);
    proposal.status == Status::Proposed && waited_seconds(proposal, now).is_some_and(|s| s > limit)
}

#[derive(Debug, Clone, Default)]
pub struct Sweep {
    pub superseded: Vec<String>,
    pub skipped: Vec<(String, String)>,
}

pub fn sweep(ctx: &Context, now: &Zoned) -> Result<Sweep> {
    let mut out = Sweep::default();
    let Some(state) = State::open(ctx, false)? else {
        return Ok(out);
    };
    let _lock = state.lock()?;
    let root = open_root(ctx)?;
    let snap = Snapshot::take_from(ctx, &root)?;
    for mut proposal in list_from(&state)? {
        if !is_stalled(ctx, &proposal, now) {
            continue;
        }
        match evaluate(ctx, &state, &root, &snap, &proposal) {
            Ok(_) => {}
            Err(Error::Conflict(_)) => {
                proposal.status = Status::Superseded;
                proposal.decided = Some(timestamp(now));
                save_record(&state, &proposal)?;
                out.superseded.push(proposal.id.clone());
            }
            Err(e) => out.skipped.push((proposal.id.clone(), e.to_string())),
        }
    }
    Ok(out)
}

pub fn supersede_stalled(ctx: &Context, now: &Zoned) -> Result<Vec<String>> {
    Ok(sweep(ctx, now)?.superseded)
}
