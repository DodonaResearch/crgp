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
use crate::snapshot::{Lookup, Snapshot, open_root};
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub covers_until: Option<f64>,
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
    sha256_bytes(text.as_bytes())
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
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
        State::open_in(ctx, &open_root(ctx)?, create)
    }

    pub fn open_in(ctx: &Context, root: &Dir, create: bool) -> Result<Option<State>> {
        let path = ctx.state_dir();
        let opened = match ctx.state_rel().filter(|r| !r.is_empty()) {
            Some(rel) => root.sub_path(&rel, create),
            None => match ctx.external_state(create) {
                Ok(Some(dir)) => Ok(dir),
                Ok(None) => Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "state folder missing",
                )),
                Err(e) => Err(e),
            },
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
}

const IDENTITY: &str = "context.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    pub id: String,
    pub root_dev: u64,
    pub root_ino: u64,
    pub root_path: String,
}

fn root_path(ctx: &Context) -> String {
    std::fs::canonicalize(&ctx.root)
        .unwrap_or_else(|_| ctx.root.clone())
        .to_string_lossy()
        .into_owned()
}

pub fn bind(ctx: &Context, root: &Dir, state: &State) -> Result<Identity> {
    bind_with_hook(ctx, root, state, &mut |_| Ok(()))
}

pub fn bind_with_hook(
    ctx: &Context,
    root: &Dir,
    state: &State,
    hook: &mut dyn FnMut(Point<'_>) -> io::Result<()>,
) -> Result<Identity> {
    let (root_dev, root_ino) = root.id().map_err(|e| io_err(&ctx.root, e))?;
    let base = state.path.join(IDENTITY);
    loop {
        match state.dir.read_file(IDENTITY, RECORD_LIMIT) {
            Ok(bytes) => {
                let identity: Identity = match serde_json::from_slice(&bytes) {
                    Ok(identity) => identity,
                    Err(e) => return Err(unreadable_identity(state, &base, &e.to_string())),
                };
                if (identity.root_dev, identity.root_ino) != (root_dev, root_ino) {
                    return Err(Error::Refused(format!(
                        "the state folder {} belongs to the context at {}, not to this one at {}; give each context its own state folder",
                        state.path.display(),
                        identity.root_path,
                        root_path(ctx)
                    )));
                }
                return Ok(identity);
            }
            Err(ReadError::Missing) => {
                let identity = Identity {
                    id: fsx::random_suffix(),
                    root_dev,
                    root_ino,
                    root_path: root_path(ctx),
                };
                let mut text = serde_json::to_string_pretty(&identity)?;
                text.push('\n');
                let staged = state
                    .dir
                    .stage(text.as_bytes())
                    .map_err(|e| io_err(&base, e))?;
                let published = hook(Point::BeforeIdentityPublish)
                    .and_then(|()| state.dir.rename_noreplace(&staged, IDENTITY));
                match published {
                    Ok(()) => {
                        state.dir.sync().map_err(|e| io_err(&base, e))?;
                        return Ok(identity);
                    }
                    Err(e) => {
                        let _ = state.dir.remove_file(&staged);
                        if e.kind() == io::ErrorKind::AlreadyExists {
                            continue;
                        }
                        return Err(io_err(&base, e));
                    }
                }
            }
            Err(e) => return Err(read_err(&base, e)),
        }
    }
}

fn unreadable_identity(state: &State, base: &Path, problem: &str) -> Error {
    let queue_empty = list_from(state).map(|l| l.is_empty()).unwrap_or(false)
        && read_journals(state).map(|j| j.is_empty()).unwrap_or(false);
    if queue_empty {
        Error::Refused(format!(
            "{} cannot be read ({problem}). No proposals or journals exist in this state folder yet, so it is safe to delete that file and run the command again; crgp never overwrites it itself",
            base.display()
        ))
    } else {
        Error::Refused(format!(
            "{} cannot be read ({problem}), and this state folder holds proposals or journals; restore the file from a backup or recreate it with this context's id before continuing. crgp never overwrites it itself",
            base.display()
        ))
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
    Ok(scan(state)?.0)
}

pub type Unreadable = Vec<(String, String)>;

fn scan(state: &State) -> Result<(Vec<Proposal>, Unreadable)> {
    let Some(proposals) = state.sub("proposals", false)? else {
        return Ok((Vec::new(), Vec::new()));
    };
    let mut out = Vec::new();
    let mut unreadable = Vec::new();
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
            Err(e) => unreadable.push((entry.name.clone(), e.to_string())),
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok((out, unreadable))
}

fn save_record(state: &State, proposal: &Proposal) -> Result<()> {
    save_record_hooked(state, proposal, &mut |_| Ok(()))
}

fn save_record_hooked(
    state: &State,
    proposal: &Proposal,
    hook: &mut dyn FnMut(Point<'_>) -> io::Result<()>,
) -> Result<()> {
    let dir = proposal_dir(state, &proposal.id)?;
    let mut text = serde_json::to_string_pretty(proposal)?;
    text.push('\n');
    let name = format!("{}.json", proposal.id);
    let written = (|| -> io::Result<()> {
        if dir.kind(&name)? == Some(EntryKind::Symlink) {
            return Err(io::Error::other(format!("{name} is a symbolic link")));
        }
        let staged = dir.stage(text.as_bytes())?;
        if let Err(e) = dir.rename(&staged, &name) {
            let _ = dir.remove_file(&staged);
            return Err(e);
        }
        hook(Point::BeforeRecordSync { id: &proposal.id })?;
        dir.sync()
    })();
    written.map_err(|e| io_err(&state.proposals_dir().join(&proposal.id), e))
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
        Ok(self.list_report()?.0)
    }

    pub fn list_report(&self) -> Result<(Vec<Proposal>, Unreadable)> {
        match State::open(self.ctx, false)? {
            Some(state) => scan(&state),
            None => Ok((Vec::new(), Vec::new())),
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
    check_proposal_count(ctx, changes.len())?;
    publish(ctx, &root, &snap, changes, summary, now)
}

pub fn propose_replacements(
    ctx: &Context,
    replacements: &[(String, String)],
    summary: Option<&str>,
    now: &Zoned,
) -> Result<Proposed> {
    check_proposal_count(ctx, replacements.len())?;
    let root = open_root(ctx)?;
    let snap = Snapshot::take_from(ctx, &root)?;
    let mut changes: Vec<FileChange> = Vec::new();
    let mut given = std::collections::HashSet::new();
    for (path, content) in replacements {
        let rel = scoped_rel(ctx, path)?;
        if !given.insert(rel.clone()) {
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
        if snap.contains(&c.path) || fsx::kind_rel(root, &c.path).is_some() {
            return Err(Error::Conflict(format!(
                "{} already exists in the context but is not a readable context file",
                c.path
            )));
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
    if summary.len() as u64 > SUMMARY_LIMIT {
        return Err(Error::Refused(format!(
            "the summary is {} bytes, over the {SUMMARY_LIMIT} byte limit",
            summary.len()
        )));
    }
    let mut proposal = Proposal {
        id: "00000000-0000".into(),
        date: timestamp(now),
        host: gethostname::gethostname().to_string_lossy().into_owned(),
        status: Status::Proposed,
        decided: None,
        summary,
        files: changes.iter().map(|c| c.path.clone()).collect(),
        patch: "00000000-0000.patch".into(),
        covers_until: None,
        added_lines: counts.added,
        removed_lines: counts.removed,
        notes: None,
        drift: None,
        flags: Some(flags),
    };
    let mut worst = proposal.clone();
    if let Some(f) = worst.flags.as_mut() {
        f.push(WAITING_FLAG.into());
    }
    worst.decided = Some(timestamp(now));
    check_artefacts(ctx, &artefacts(&worst, &report, &patch, &bases)?)?;
    check_journal_size(&changes)?;
    let state = State::open_in(ctx, root, true)?
        .ok_or_else(|| Error::Proposal("no state folder".into()))?;
    let _lock = state.lock()?;
    bind(ctx, root, &state)?;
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
    if waiting > 0
        && let Some(f) = proposal.flags.as_mut()
    {
        f.push(WAITING_FLAG.into());
    }
    let proposals = state
        .sub("proposals", true)?
        .ok_or_else(|| Error::Proposal("proposals folder missing".into()))?;
    let id = reserve_id(&proposals, &state, now)?;
    proposal.id = id.clone();
    proposal.patch = format!("{id}.patch");
    let files = artefacts(&proposal, &report, &patch, &bases)?;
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

const WAITING_FLAG: &str = "another proposal is already waiting for review";
const SUMMARY_LIMIT: u64 = RECORD_LIMIT / 2;

fn artefacts(
    proposal: &Proposal,
    report: &Report,
    patch: &str,
    bases: &BTreeMap<String, Option<String>>,
) -> Result<[(String, String); 4]> {
    let id = &proposal.id;
    let mut record = serde_json::to_string_pretty(proposal)?;
    record.push('\n');
    let mut bases_text = serde_json::to_string_pretty(bases)?;
    bases_text.push('\n');
    Ok([
        (format!("{id}.patch"), patch.to_string()),
        (format!("{id}.md"), summary_markdown(proposal, report)),
        (format!("{id}.bases.json"), bases_text),
        (format!("{id}.json"), record),
    ])
}

fn check_artefacts(ctx: &Context, files: &[(String, String); 4]) -> Result<()> {
    let limits = [
        patch_limit(ctx),
        patch_limit(ctx),
        RECORD_LIMIT,
        RECORD_LIMIT,
    ];
    for ((name, text), limit) in files.iter().zip(limits) {
        if text.len() as u64 > limit {
            let what = name.split_once('.').map(|(_, ext)| ext).unwrap_or(name);
            return Err(Error::Refused(format!(
                "the proposal's {what} file would be {} bytes, over the {limit} byte limit a reviewer can read",
                text.len()
            )));
        }
    }
    Ok(())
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
    let before: std::collections::HashSet<&str> = change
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
        flags.push("adds control or invisible characters".into());
    }
    if changes
        .iter()
        .filter_map(|c| c.after.as_deref())
        .any(|text| {
            crate::frontmatter::parse_lenient(text)
                .0
                .values()
                .any(hidden_in_value)
        })
    {
        flags.push(
            "frontmatter holds control or invisible characters once its JSON is decoded".into(),
        );
    }
    flags
}

fn hidden_in_value(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::String(s) => crate::text::has_hidden(s) || s.contains('\n'),
        serde_json::Value::Array(items) => items.iter().any(hidden_in_value),
        serde_json::Value::Object(map) => map
            .iter()
            .any(|(k, v)| crate::text::has_hidden(k) || hidden_in_value(v)),
        _ => false,
    }
}

fn check_proposal_count(ctx: &Context, count: usize) -> Result<()> {
    let max = ctx.config.limits.max_files_per_proposal;
    if count > max {
        return Err(Error::Refused(format!(
            "the proposal names {count} files, over limits.max_files_per_proposal ({max})"
        )));
    }
    Ok(())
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
        match (hash, snap.lookup(path)) {
            (_, Lookup::Unreadable(problem)) => {
                return Err(Error::Proposal(format!(
                    "{path} cannot be read ({problem}), so the proposal cannot be evaluated"
                )));
            }
            (None, Lookup::Missing) if fsx::kind_rel(root, path).is_none() => {}
            (None, _) => {
                return Err(Error::Conflict(format!(
                    "{path} now exists, but the proposal creates it"
                )));
            }
            (Some(h), Lookup::Text(text)) if &sha256(text) == h => {}
            (Some(_), _) => {
                return Err(Error::Conflict(format!(
                    "{path} has changed since the proposal was made"
                )));
            }
        }
    }
    let patch = read_patch(ctx, state, proposal)?;
    let changes = apply_patch(&patch, |p| snap.text(p).map(str::to_string))?;
    let mut touched: Vec<&str> = changes.iter().map(|c| c.path.as_str()).collect();
    touched.sort_unstable();
    let based: Vec<&str> = bases.keys().map(String::as_str).collect();
    if touched != based {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Point<'a> {
    BeforeCommit { index: usize, path: &'a str },
    BeforeSync { index: usize, path: &'a str },
    BeforeArchive,
    RecoverSync { path: &'a str },
    AfterStage { index: usize },
    BeforeOwnership { index: usize },
    RestoreStaged { path: &'a str },
    BeforeLabel { index: usize },
    BeforeRecordSync { id: &'a str },
    BeforeIdentityPublish,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Prepared,
    Committing,
    Committed,
    Archived,
    Rejected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Journal {
    pub proposal: String,
    pub context: String,
    pub root_dev: u64,
    pub root_ino: u64,
    pub phase: Phase,
    pub backup: Option<String>,
    pub changes: Vec<JournalChange>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JournalChange {
    pub path: String,
    pub existed_before: bool,
    pub exists_after: bool,
    pub base_sha256: Option<String>,
    pub after_sha256: Option<String>,
    pub staged: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_perms: Option<JournalPerms>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restore_staged: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JournalPerms {
    pub mode: String,
    pub uid: u32,
    pub gid: u32,
}

impl JournalPerms {
    fn from_perms(p: fsx::Perms) -> JournalPerms {
        JournalPerms {
            mode: p.mode_octal(),
            uid: p.uid,
            gid: p.gid,
        }
    }

    fn perms(&self) -> Option<fsx::Perms> {
        fsx::Perms::from_parts(&self.mode, self.uid, self.gid)
    }
}

fn journal_change(
    c: &FileChange,
    staged: Option<String>,
    perms: Option<fsx::Perms>,
    label: Option<&[u8]>,
) -> JournalChange {
    JournalChange {
        path: c.path.clone(),
        existed_before: c.before.is_some(),
        exists_after: c.after.is_some(),
        base_sha256: c.before.as_deref().map(sha256),
        after_sha256: c.after.as_deref().map(sha256),
        staged,
        base_perms: perms.map(JournalPerms::from_perms),
        restore_staged: None,
        base_label: label.map(hex_encode),
    }
}

fn check_journal_size(changes: &[FileChange]) -> Result<()> {
    let largest = Journal {
        proposal: "00000000-0000".into(),
        context: "0".repeat(24),
        root_dev: u64::MAX,
        root_ino: u64::MAX,
        phase: Phase::Committing,
        backup: Some(format!("00000000-0000-00000000-000000-{}", "0".repeat(6))),
        changes: changes
            .iter()
            .map(|c| {
                let mut jc = journal_change(
                    c,
                    Some(format!(".crgp-stage-{}", "0".repeat(24))),
                    None,
                    Some(&[0u8; 255]),
                );
                jc.restore_staged = Some(format!(".crgp-stage-{}", "0".repeat(24)));
                jc.base_perms = Some(JournalPerms {
                    mode: "7777".into(),
                    uid: u32::MAX,
                    gid: u32::MAX,
                });
                jc
            })
            .collect(),
    };
    let size = serde_json::to_string_pretty(&largest)?.len() as u64;
    if size > RECORD_LIMIT {
        return Err(Error::Refused(format!(
            "applying this change would need a journal of {size} bytes, over the {RECORD_LIMIT} byte limit recovery can read; split it into smaller proposals"
        )));
    }
    Ok(())
}

const JOURNAL: &str = "journal";

fn write_journal(state: &State, journal: &Journal) -> Result<()> {
    let dir = state
        .sub(JOURNAL, true)?
        .ok_or_else(|| Error::Proposal("journal folder missing".into()))?;
    let text = serde_json::to_string_pretty(journal)?;
    let name = format!("{}.json", journal.proposal);
    dir.write_atomic(&name, text.as_bytes())
        .and_then(|()| state.dir.sync())
        .map_err(|e| io_err(&state.path.join(JOURNAL), e))
}

fn remove_journal(state: &State, id: &str) -> Result<()> {
    if let Some(dir) = state.sub(JOURNAL, false)? {
        match dir.remove_file(&format!("{id}.json")) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_err(&state.path.join(JOURNAL), e)),
        }
        dir.sync()
            .map_err(|e| io_err(&state.path.join(JOURNAL), e))?;
    }
    Ok(())
}

fn read_journals(state: &State) -> Result<Vec<Journal>> {
    let Some(dir) = state.sub(JOURNAL, false)? else {
        return Ok(Vec::new());
    };
    let base = state.path.join(JOURNAL);
    let mut out = Vec::new();
    for entry in dir.entries().map_err(|e| io_err(&base, e))? {
        if entry.name.starts_with('.') || !entry.name.ends_with(".json") {
            continue;
        }
        let text = read_in(&dir, &base, &entry.name, RECORD_LIMIT)?;
        let journal: Journal = serde_json::from_str(&text)
            .map_err(|e| Error::Proposal(format!("{}: {e}", base.join(&entry.name).display())))?;
        out.push(journal);
    }
    Ok(out)
}

fn parts_of(rel: &str) -> (Vec<&str>, &str) {
    fsx::split(rel)
}

fn discard_staged(root: &Dir, journal: &Journal, state_id: Option<fsx::DirId>) -> Result<()> {
    for c in &journal.changes {
        for tmp in [&c.staged, &c.restore_staged].into_iter().flatten() {
            let (parents, _) = parts_of(&c.path);
            let fail = |e: io::Error| io_err(Path::new(&c.path), e);
            let dir = match fsx::open_guarded(root, &parents, false, state_id) {
                Ok(dir) => dir,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(fail(e)),
            };
            match dir.remove_file(tmp) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(fail(e)),
            }
            dir.sync().map_err(fail)?;
        }
    }
    Ok(())
}

fn finish_committed(
    state: &State,
    journal: &Journal,
    now: &Zoned,
    hook: &mut dyn FnMut(Point<'_>) -> io::Result<()>,
) -> Result<()> {
    let mut proposal = load_from(state, &journal.proposal)?;
    let target = if journal.phase == Phase::Rejected {
        Status::Rejected
    } else {
        Status::Applied
    };
    if proposal.status == Status::Proposed {
        proposal.status = target;
        proposal.decided = Some(timestamp(now));
        save_record_hooked(state, &proposal, hook)?;
    } else {
        let dir = proposal_dir(state, &proposal.id)?;
        hook(Point::BeforeRecordSync { id: &proposal.id })
            .and_then(|()| dir.sync())
            .map_err(|e| io_err(&state.proposals_dir().join(&proposal.id), e))?;
    }
    archive(state, &proposal)?;
    remove_journal(state, &journal.proposal)
}

fn check_journal_owner(root: &Dir, identity: &Identity, journal: &Journal) -> Result<()> {
    let root_id = root.id().ok();
    if journal.context != identity.id || root_id != Some((journal.root_dev, journal.root_ino)) {
        return Err(Error::Refused(format!(
            "the journal for {} was written for another context; refusing to act on it",
            journal.proposal
        )));
    }
    Ok(())
}

fn journal_gate(root: &Dir, state: &State, identity: &Identity, now: &Zoned) -> Result<()> {
    let state_id = state.dir.id().ok();
    for journal in read_journals(state)? {
        check_journal_owner(root, identity, &journal)?;
        match journal.phase {
            Phase::Prepared => {
                discard_staged(root, &journal, state_id)?;
                remove_journal(state, &journal.proposal)?;
            }
            Phase::Committed | Phase::Archived | Phase::Rejected => {
                finish_committed(state, &journal, now, &mut |_| Ok(()))?
            }
            Phase::Committing => {
                return Err(Error::Refused(format!(
                    "an interrupted apply of {} left the context partly changed; run crgp review recover to restore the files it touched from {}",
                    journal.proposal,
                    journal
                        .backup
                        .as_deref()
                        .map(|b| state.path.join("backups").join(b).display().to_string())
                        .unwrap_or_else(|| "the backups".into())
                )));
            }
        }
    }
    Ok(())
}

pub fn apply(ctx: &Context, id: &str, now: &Zoned) -> Result<Applied> {
    apply_with_hook(ctx, id, now, &mut |_| Ok(()))
}

struct Staged {
    dir: Dir,
    dir_id: fsx::DirId,
    parents: Vec<String>,
    name: String,
    staged: Option<String>,
    perms: Option<fsx::Perms>,
    target_id: Option<fsx::DirId>,
    label_attr: String,
    label: Option<Vec<u8>>,
}

impl Staged {
    fn carried(&self) -> Option<(&str, &[u8])> {
        self.label.as_deref().map(|v| (self.label_attr.as_str(), v))
    }
}

pub fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn hex_decode(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

fn verify_live(
    root: &Dir,
    s: &Staged,
    change: &FileChange,
    state_id: Option<fsx::DirId>,
    max: u64,
) -> io::Result<()> {
    let parents: Vec<&str> = s.parents.iter().map(String::as_str).collect();
    let current = fsx::open_guarded(root, &parents, false, state_id)?;
    if current.id()? != s.dir_id {
        return Err(io::Error::other(format!(
            "the folder holding {} was moved or replaced during the apply",
            change.path
        )));
    }
    match &change.before {
        None => {
            if s.dir.kind(&s.name)?.is_some() {
                return Err(io::Error::other(format!(
                    "{} was created by another writer during the apply",
                    change.path
                )));
            }
        }
        Some(before) => {
            let live = s
                .dir
                .read_file(&s.name, max)
                .map_err(|e| io::Error::other(format!("{}: {e}", change.path)))?;
            if Sha256::digest(&live).as_slice() != Sha256::digest(before.as_bytes()).as_slice() {
                return Err(io::Error::other(format!(
                    "{} was changed by another writer during the apply",
                    change.path
                )));
            }
            if s.dir.entry_id(&s.name)? != s.target_id
                || s.dir.perms(&s.name)? != s.perms
                || s.dir.label(&s.name, &s.label_attr)? != s.label
            {
                return Err(io::Error::other(format!(
                    "the identity, mode, owner or group of {} changed during the apply",
                    change.path
                )));
            }
            if let Some(problem) = s.dir.metadata_problem_with(&s.name, &s.label_attr)? {
                return Err(io::Error::other(format!(
                    "{} {problem}; crgp only replaces plain files",
                    change.path
                )));
            }
        }
    }
    if change.after.is_some()
        && let Some(problem) = s.dir.inherited_acl_problem()?
    {
        return Err(io::Error::other(format!("{}: {problem}", change.path)));
    }
    Ok(())
}

pub fn apply_with_hook(
    ctx: &Context,
    id: &str,
    now: &Zoned,
    hook: &mut dyn FnMut(Point<'_>) -> io::Result<()>,
) -> Result<Applied> {
    check_id(id)?;
    let root = open_root(ctx)?;
    let state = State::open_in(ctx, &root, false)?
        .ok_or_else(|| Error::Proposal(format!("no proposal {id}")))?;
    let _lock = state.lock()?;
    let identity = bind(ctx, &root, &state)?;
    journal_gate(&root, &state, &identity, now)?;
    let state_id = state.dir.id().ok();
    let mut proposal = load_from(&state, id)?;
    if proposal.status != Status::Proposed {
        return Err(Error::Refused(format!(
            "proposal {id} is {}; only a proposed change can be applied",
            proposal.status.as_str()
        )));
    }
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
    check_sizes(ctx, &changes).map_err(|e| {
        Error::Refused(format!(
            "{id} is not applied under the current limits: {e}; reject it, or raise the limit in crgp.toml"
        ))
    })?;
    check_journal_size(&changes)?;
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
    let max = ctx.config.limits.max_file_bytes;
    preflight(&root, &changes, state_id, ctx.label_attribute())?;

    let stamp = now.strftime("%Y%m%d-%H%M%S").to_string();
    let backup_name = format!("{id}-{stamp}-{}", &fsx::random_suffix()[..6]);
    let backup_path = state.path.join("backups").join(&backup_name);
    let needs_backup = changes.iter().any(|c| c.before.is_some());
    if needs_backup {
        let backups = state
            .sub("backups", true)?
            .ok_or_else(|| Error::Proposal("backups folder missing".into()))?;
        let written = (|| -> io::Result<()> {
            let dir = backups.create_dir(&backup_name, fsx::private_dir_mode())?;
            for c in changes.iter().filter(|c| c.before.is_some()) {
                let (parent, name) = fsx::parent_of(&dir, &c.path, true)?;
                let (live_parent, live_name) = parts_of(&c.path);
                let owner = fsx::open_guarded(&root, &live_parent, false, state_id)
                    .ok()
                    .and_then(|d| d.perms(live_name).ok().flatten());
                let private = owner.map(|p| fsx::Perms { mode: 0o600, ..p });
                parent.write_new_with(
                    &name,
                    c.before.as_deref().unwrap_or("").as_bytes(),
                    private,
                )?;
                parent.sync()?;
            }
            dir.sync()?;
            backups.sync()?;
            state.dir.sync()
        })();
        written.map_err(|e| io_err(&backup_path, e))?;
    }

    let mut staged: Vec<Staged> = Vec::new();
    let mut journal = Journal {
        proposal: id.to_string(),
        context: identity.id.clone(),
        root_dev: identity.root_dev,
        root_ino: identity.root_ino,
        phase: Phase::Prepared,
        backup: needs_backup.then(|| backup_name.clone()),
        changes: Vec::new(),
    };
    for c in &changes {
        let step = (|| -> io::Result<Staged> {
            let (parents, name) = parts_of(&c.path);
            let dir = fsx::open_guarded(&root, &parents, c.after.is_some(), state_id)?;
            match dir.kind(name)? {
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
            if let Some(problem) = dir.metadata_problem_with(name, ctx.label_attribute())? {
                return Err(io::Error::other(format!(
                    "{} {problem}; crgp only replaces plain files",
                    c.path
                )));
            }
            if c.after.is_some()
                && let Some(problem) = dir.inherited_acl_problem()?
            {
                return Err(io::Error::other(format!("{}: {problem}", c.path)));
            }
            let perms = if c.before.is_some() {
                dir.perms(name)?
            } else {
                None
            };
            let label = if c.before.is_some() {
                dir.label(name, ctx.label_attribute())?
            } else {
                None
            };
            Ok(Staged {
                dir_id: dir.id()?,
                target_id: dir.entry_id(name)?,
                label_attr: ctx.label_attribute().to_string(),
                label,
                dir,
                parents: parents.iter().map(|p| p.to_string()).collect(),
                name: name.to_string(),
                staged: c.after.as_ref().map(|_| fsx::stage_name()),
                perms,
            })
        })();
        match step {
            Ok(s) => {
                journal.changes.push(journal_change(
                    c,
                    s.staged.clone(),
                    s.perms,
                    s.label.as_deref(),
                ));
                staged.push(s);
            }
            Err(e) => {
                return Err(Error::Refused(format!(
                    "could not prepare {}: {e}; nothing was changed",
                    c.path
                )));
            }
        }
    }
    write_journal(&state, &journal)?;
    let mut sources: Vec<Option<(fsx::DirId, fsx::Perms)>> = vec![None; changes.len()];
    for (i, (c, s)) in changes.iter().zip(&staged).enumerate() {
        let created = match (&c.after, &s.staged, s.perms) {
            (Some(text), Some(tmp), Some(perms)) => s
                .dir
                .create_private(tmp, text.as_bytes())
                .and_then(|file| {
                    hook(Point::BeforeOwnership { index: i })
                        .and_then(|()| fsx::finish_perms(&file, perms))
                        .and_then(|()| match s.carried() {
                            Some((attr, value)) => hook(Point::BeforeLabel { index: i })
                                .and_then(|()| fsx::carry_label(&file, attr, value)),
                            None => Ok(()),
                        })
                })
                .and_then(|()| hook(Point::AfterStage { index: i })),
            (Some(text), Some(tmp), None) => s
                .dir
                .write_new_with(tmp, text.as_bytes(), None)
                .and_then(|()| hook(Point::AfterStage { index: i })),
            _ => Ok(()),
        };
        let captured = created.and_then(|()| match &s.staged {
            Some(tmp) => match (s.dir.entry_id(tmp)?, s.dir.perms(tmp)?) {
                (Some(staged_id), Some(staged_perms)) => {
                    sources[i] = Some((staged_id, staged_perms));
                    Ok(())
                }
                _ => Err(io::Error::other("the staged copy vanished")),
            },
            None => Ok(()),
        });
        if let Err(e) = captured {
            return Err(abandon(
                &state,
                id,
                &staged,
                &format!("could not stage {}: {e}; nothing was changed", c.path),
            ));
        }
    }
    journal.phase = Phase::Committing;
    if let Err(e) = write_journal(&state, &journal) {
        return Err(abandon(
            &state,
            id,
            &staged,
            &format!("could not record the commit phase ({e}); nothing was changed"),
        ));
    }
    let mut published: Vec<Option<fsx::DirId>> = vec![None; changes.len()];

    let mut mutated = vec![false; changes.len()];
    let mut failure: Option<(String, io::Error)> = None;
    for (i, (c, s)) in changes.iter().zip(&staged).enumerate() {
        let result = (|| -> io::Result<()> {
            hook(Point::BeforeCommit {
                index: i,
                path: &c.path,
            })?;
            verify_live(&root, s, c, state_id, max)?;
            verify_source(s, c, sources[i], max)?;
            match (&s.staged, &c.before) {
                (Some(tmp), None) => s.dir.rename_noreplace(tmp, &s.name)?,
                (Some(tmp), Some(_)) => s.dir.rename(tmp, &s.name)?,
                (None, _) => s.dir.remove_file(&s.name)?,
            }
            mutated[i] = true;
            published[i] = s.dir.entry_id(&s.name).ok().flatten();
            hook(Point::BeforeSync {
                index: i,
                path: &c.path,
            })?;
            s.dir.sync()
        })();
        if let Err(e) = result {
            failure = Some((c.path.clone(), e));
            break;
        }
    }
    if let Some((path, e)) = failure {
        let unmutated: Vec<&Staged> = staged
            .iter()
            .zip(&mutated)
            .filter(|(_, m)| !**m)
            .map(|(s, _)| s)
            .collect();
        let mut rollback_errors = Vec::new();
        for s in unmutated {
            if let Err(err) = discard_one(s) {
                rollback_errors.push(format!("{}: {err}", s.name));
            }
        }
        for ((c, jc), m) in changes.iter().zip(journal.changes.iter_mut()).zip(&mutated) {
            jc.restore_staged = (*m && c.before.is_some()).then(fsx::stage_name);
        }
        if let Err(err) = write_journal(&state, &journal) {
            return Err(Error::Refused(format!(
                "applying {id} failed at {path} ({e}) and the rollback could not be journalled ({err}); run crgp review recover"
            )));
        }
        for (((c, s), m), jc) in changes
            .iter()
            .zip(&staged)
            .zip(&mutated)
            .zip(&journal.changes)
            .rev()
        {
            if !*m {
                continue;
            }
            let index = changes.iter().position(|x| x.path == c.path).unwrap_or(0);
            if let Err(err) = revalidate_undo(&root, s, c, published[index], state_id, max) {
                rollback_errors.push(format!("{}: conflict: {err}", c.path));
                continue;
            }
            let undone = match (&c.before, &jc.restore_staged) {
                (Some(text), Some(tmp)) => s
                    .dir
                    .create_carrying(tmp, text.as_bytes(), s.perms, s.carried())
                    .and_then(|()| {
                        let restored = (|| -> io::Result<()> {
                            revalidate_undo(&root, s, c, published[index], state_id, max)?;
                            verify_restore_stage(s, tmp, text)?;
                            s.dir.rename(tmp, &s.name)?;
                            s.dir.sync()
                        })();
                        if restored.is_err() {
                            let _ = s.dir.remove_file(tmp);
                        }
                        restored
                    }),
                (Some(_), None) => Err(io::Error::other("no staging name was journalled")),
                (None, _) => match s.dir.remove_file(&s.name) {
                    Ok(()) => s.dir.sync(),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => s.dir.sync(),
                    Err(e) => Err(e),
                },
            };
            if let Err(err) = undone {
                rollback_errors.push(format!("{}: {err}", c.path));
            }
        }
        if rollback_errors.is_empty() {
            remove_journal(&state, id)?;
            return Err(Error::Refused(format!(
                "applying {id} failed at {path} ({e}); every change was rolled back"
            )));
        }
        return Err(Error::Refused(format!(
            "applying {id} failed at {path} ({e}) and the rollback also failed ({}); run crgp review recover to restore from {}",
            rollback_errors.join("; "),
            backup_path.display()
        )));
    }

    journal.phase = Phase::Committed;
    for jc in journal.changes.iter_mut() {
        jc.staged = None;
    }
    write_journal(&state, &journal)?;
    proposal.status = Status::Applied;
    proposal.decided = Some(timestamp(now));
    save_record_hooked(&state, &proposal, hook)?;
    let archived = hook(Point::BeforeArchive)
        .map_err(|e| io_err(&state.path.join("archive"), e))
        .and_then(|()| archive(&state, &proposal));
    if let Err(e) = archived {
        return Err(Error::Refused(format!(
            "{id} was applied, but archiving it failed ({e}); the journal records the apply as committed and the next review command finishes it"
        )));
    }
    journal.phase = Phase::Archived;
    write_journal(&state, &journal)?;
    remove_journal(&state, id)?;
    Ok(Applied {
        proposal,
        backup: needs_backup.then_some(backup_path),
        changes,
    })
}

fn discard_one(s: &Staged) -> io::Result<()> {
    if let Some(tmp) = &s.staged {
        match s.dir.remove_file(tmp) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        s.dir.sync()?;
    }
    Ok(())
}

fn abandon(state: &State, id: &str, staged: &[Staged], message: &str) -> Error {
    let cleanup: io::Result<()> = staged.iter().try_for_each(discard_one);
    match cleanup {
        Ok(()) => match remove_journal(state, id) {
            Ok(()) => Error::Refused(message.to_string()),
            Err(e) => Error::Refused(format!("{message}; the journal could not be removed ({e})")),
        },
        Err(e) => Error::Refused(format!(
            "{message}; removing the staging files failed ({e}), so the journal is kept and the next review command retries"
        )),
    }
}

fn hash_file(dir: &Dir, name: &str, max: u64) -> io::Result<Option<String>> {
    match stream_hash(dir, name, max) {
        Ok(h) => Ok(Some(h)),
        Err(ReadError::Missing) => Ok(None),
        Err(ReadError::Io(e)) => Err(e),
        Err(other) => Err(io::Error::other(other.to_string())),
    }
}

fn verify_source(
    s: &Staged,
    c: &FileChange,
    source: Option<(fsx::DirId, fsx::Perms)>,
    max: u64,
) -> io::Result<()> {
    let (Some(tmp), Some(after)) = (&s.staged, &c.after) else {
        return Ok(());
    };
    let changed = || {
        io::Error::other(format!(
            "the staged copy of {} changed before it was published",
            c.path
        ))
    };
    let Some((staged_id, staged_perms)) = source else {
        return Err(changed());
    };
    if s.dir.entry_id(tmp)? != Some(staged_id) || s.dir.perms(tmp)? != Some(staged_perms) {
        return Err(changed());
    }
    if s.dir.metadata_problem_with(tmp, &s.label_attr)?.is_some() {
        return Err(changed());
    }
    if c.before.is_some() && s.dir.label(tmp, &s.label_attr)? != s.label {
        return Err(changed());
    }
    if hash_file(&s.dir, tmp, max.max(after.len() as u64))? != Some(sha256(after)) {
        return Err(changed());
    }
    Ok(())
}

fn verify_restore_stage(s: &Staged, tmp: &str, text: &str) -> io::Result<()> {
    let changed = || io::Error::other("the restore copy changed before it was published");
    if s.dir.perms(tmp)? != s.perms || s.dir.label(tmp, &s.label_attr)? != s.label {
        return Err(changed());
    }
    if hash_file(&s.dir, tmp, text.len() as u64)? != Some(sha256(text)) {
        return Err(changed());
    }
    Ok(())
}

fn revalidate_undo(
    root: &Dir,
    s: &Staged,
    c: &FileChange,
    published: Option<fsx::DirId>,
    state_id: Option<fsx::DirId>,
    max: u64,
) -> io::Result<()> {
    let parents: Vec<&str> = s.parents.iter().map(String::as_str).collect();
    if fsx::open_guarded(root, &parents, false, state_id)?.id()? != s.dir_id {
        return Err(io::Error::other("its folder was moved or replaced"));
    }
    match &c.after {
        Some(after) => {
            if s.dir.entry_id(&s.name)? != published {
                return Err(io::Error::other("the file was replaced by another writer"));
            }
            if hash_file(&s.dir, &s.name, max)? != Some(sha256(after)) {
                return Err(io::Error::other("the file was edited by another writer"));
            }
            if c.before.is_some()
                && (s.dir.perms(&s.name)? != s.perms
                    || s.dir.label(&s.name, &s.label_attr)? != s.label)
            {
                return Err(io::Error::other(
                    "the file's mode, owner, group or label was changed by another writer",
                ));
            }
            if c.before.is_some()
                && let Some(problem) = s.dir.inherited_acl_problem()?
            {
                return Err(io::Error::other(problem));
            }
            if let Some(problem) = s.dir.metadata_problem_with(&s.name, &s.label_attr)? {
                return Err(io::Error::other(problem));
            }
        }
        None => {
            if s.dir.kind(&s.name)?.is_some() {
                return Err(io::Error::other("another writer recreated the file"));
            }
        }
    }
    Ok(())
}

fn preflight(
    root: &Dir,
    changes: &[FileChange],
    state_id: Option<fsx::DirId>,
    label: &str,
) -> Result<()> {
    for c in changes {
        let (parents, name) = parts_of(&c.path);
        let fail = |e: io::Error| io_err(Path::new(&c.path), e);
        let mut depth = parents.len();
        let dir = loop {
            match fsx::open_guarded(root, &parents[..depth], false, state_id) {
                Ok(dir) => break dir,
                Err(e) if e.kind() == io::ErrorKind::NotFound && depth > 0 => depth -= 1,
                Err(e) => return Err(fail(e)),
            }
        };
        if depth == parents.len()
            && let Some(problem) = dir.metadata_problem_with(name, label).map_err(fail)?
        {
            return Err(Error::Refused(format!(
                "{} {problem}; crgp only replaces plain files, and nothing was written",
                c.path
            )));
        }
        if c.after.is_some()
            && let Some(problem) = dir.inherited_acl_problem().map_err(fail)?
        {
            return Err(Error::Refused(format!(
                "{}: {problem}; nothing was written",
                c.path
            )));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Default)]
pub struct Recovered {
    pub restored: Vec<String>,
    pub finished: Vec<(String, Status)>,
    pub discarded: Vec<String>,
    pub unresolved: Vec<(String, Vec<String>)>,
}

impl Recovered {
    pub fn finished_ids(&self) -> Vec<String> {
        self.finished.iter().map(|(id, _)| id.clone()).collect()
    }
}

pub fn recover(ctx: &Context, now: &Zoned) -> Result<Recovered> {
    recover_with_hook(ctx, now, &mut |_| Ok(()))
}

pub fn recover_with_hook(
    ctx: &Context,
    now: &Zoned,
    hook: &mut dyn FnMut(Point<'_>) -> io::Result<()>,
) -> Result<Recovered> {
    let mut out = Recovered::default();
    let root = open_root(ctx)?;
    let Some(state) = State::open_in(ctx, &root, false)? else {
        return Ok(out);
    };
    let _lock = state.lock()?;
    let identity = bind(ctx, &root, &state)?;
    let state_id = state.dir.id().ok();
    for journal in read_journals(&state)? {
        check_journal_owner(&root, &identity, &journal)?;
        match journal.phase {
            Phase::Prepared => {
                discard_staged(&root, &journal, state_id)?;
                remove_journal(&state, &journal.proposal)?;
                out.discarded.push(journal.proposal);
            }
            Phase::Committed | Phase::Archived | Phase::Rejected => {
                finish_committed(&state, &journal, now, hook)?;
                let decision = if journal.phase == Phase::Rejected {
                    Status::Rejected
                } else {
                    Status::Applied
                };
                out.finished.push((journal.proposal, decision));
            }
            Phase::Committing => {
                let mut journal = journal;
                let unexpected = restore(
                    &root,
                    &state,
                    &mut journal,
                    state_id,
                    ctx.config.limits.max_file_bytes,
                    ctx.label_attribute(),
                    hook,
                )?;
                if unexpected.is_empty() {
                    discard_staged(&root, &journal, state_id)?;
                    remove_journal(&state, &journal.proposal)?;
                    out.restored.push(journal.proposal);
                } else {
                    out.unresolved.push((journal.proposal, unexpected));
                }
            }
        }
    }
    Ok(out)
}

fn stream_hash(dir: &Dir, name: &str, max: u64) -> std::result::Result<String, ReadError> {
    use std::io::Read;
    let mut reader = dir.open_read(name, max)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 65_536];
    let mut total: u64 = 0;
    loop {
        let n = reader.read(&mut buffer).map_err(ReadError::Io)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > max {
            return Err(ReadError::TooLarge(max));
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

fn verified_backup(backups: &Dir, c: &JournalChange, max: u64) -> Result<Option<Vec<u8>>> {
    let bytes = match fsx::read_rel(backups, &c.path, max) {
        Ok(bytes) => bytes,
        Err(ReadError::Io(e)) => return Err(io_err(Path::new(&c.path), e)),
        Err(_) => return Ok(None),
    };
    let matches = c
        .base_sha256
        .as_deref()
        .is_some_and(|base| sha256_bytes(&bytes) == base);
    Ok(matches.then_some(bytes))
}

fn damaged(c: &JournalChange) -> String {
    format!(
        "the backup of {} is missing or does not match the content recorded before the apply; the live file was left as it is",
        c.path
    )
}

struct Seen {
    parent: fsx::DirId,
    hash: Option<String>,
    id: Option<fsx::DirId>,
    perms: Option<fsx::Perms>,
    label: Option<Vec<u8>>,
}

enum Step {
    Keep,
    Write(Vec<u8>),
    Remove,
}

fn restore(
    root: &Dir,
    state: &State,
    journal: &mut Journal,
    state_id: Option<fsx::DirId>,
    max: u64,
    label: &str,
    hook: &mut dyn FnMut(Point<'_>) -> io::Result<()>,
) -> Result<Vec<String>> {
    let backups = |journal: &Journal| -> Result<Dir> {
        let name = journal
            .backup
            .as_deref()
            .ok_or_else(|| Error::Proposal("the journal records no backup".into()))?;
        state
            .sub("backups", false)?
            .ok_or_else(|| Error::Proposal("backups folder missing".into()))?
            .sub(name)
            .map_err(|e| io_err(&state.path.join("backups").join(name), e))
    };
    let mut unexpected = Vec::new();
    let mut plan: Vec<(Dir, String, Step)> = Vec::new();
    let mut expected: Vec<Seen> = Vec::new();
    for c in &journal.changes {
        let (parents, name) = parts_of(&c.path);
        let fail = |e: io::Error| io_err(Path::new(&c.path), e);
        let dir = fsx::open_guarded(root, &parents, false, state_id).map_err(fail)?;
        let hash = match dir.kind(name).map_err(fail)? {
            None => None,
            Some(EntryKind::File) => match stream_hash(&dir, name, max) {
                Ok(hash) => Some(hash),
                Err(ReadError::Io(e)) => return Err(fail(e)),
                Err(problem) => {
                    unexpected.push(format!("{} {problem}; left for the steward", c.path));
                    continue;
                }
            },
            Some(_) => {
                unexpected.push(format!("{} is no longer a regular file", c.path));
                continue;
            }
        };
        let base = c.base_sha256.as_deref();
        let after = c.after_sha256.as_deref();
        let step = match (hash.as_deref(), base, after) {
            (Some(h), Some(b), _) if h == b => Step::Keep,
            (Some(h), _, Some(a)) if h == a && !c.existed_before => Step::Remove,
            (Some(h), _, Some(a)) if h == a => match verified_backup(&backups(journal)?, c, max)? {
                Some(bytes) => Step::Write(bytes),
                None => {
                    unexpected.push(damaged(c));
                    continue;
                }
            },
            (None, Some(_), None) => match verified_backup(&backups(journal)?, c, max)? {
                Some(bytes) => Step::Write(bytes),
                None => {
                    unexpected.push(damaged(c));
                    continue;
                }
            },
            (None, None, _) => Step::Keep,
            _ => {
                unexpected.push(format!(
                    "{} holds content that is neither its state before the apply nor after it; left for the steward",
                    c.path
                ));
                continue;
            }
        };
        if matches!(step, Step::Write(_)) {
            if let Some(problem) = dir.metadata_problem_with(name, label).map_err(fail)? {
                unexpected.push(format!("{} {problem}; left for the steward", c.path));
                continue;
            }
            if let Some(problem) = dir.inherited_acl_problem().map_err(fail)? {
                unexpected.push(format!("{}: {problem}; left for the steward", c.path));
                continue;
            }
        }
        let parent_id = dir.id().map_err(fail)?;
        expected.push(Seen {
            parent: parent_id,
            hash: hash.clone(),
            id: dir.entry_id(name).map_err(fail)?,
            perms: dir.perms(name).map_err(fail)?,
            label: dir.label(name, label).map_err(fail)?,
        });
        plan.push((dir, name.to_string(), step));
    }
    if !unexpected.is_empty() {
        return Ok(unexpected);
    }
    discard_restore_staged(&plan, journal)?;
    for (c, (_, _, step)) in journal.changes.iter_mut().zip(&plan) {
        c.restore_staged = matches!(step, Step::Write(_)).then(fsx::stage_name);
    }
    write_journal(state, journal)?;
    let mut conflicts = Vec::new();
    for ((c, (dir, name, step)), seen) in journal.changes.iter().zip(&plan).zip(&expected) {
        let fail = |e: io::Error| io_err(Path::new(&c.path), e);
        let parents: Vec<&str> = parts_of(&c.path).0;
        let unchanged = |dir: &Dir| -> io::Result<bool> {
            let parent = fsx::open_guarded(root, &parents, false, state_id)?;
            Ok(parent.id()? == seen.parent
                && dir.entry_id(name)? == seen.id
                && dir.perms(name)? == seen.perms
                && dir.label(name, label)? == seen.label
                && hash_file(dir, name, max)? == seen.hash
                && dir.metadata_problem_with(name, label)?.is_none())
        };
        let conflict = || format!("{} changed during recovery; left for the steward", c.path);
        match step {
            Step::Keep => {}
            Step::Remove => {
                if !unchanged(dir).map_err(fail)? {
                    conflicts.push(conflict());
                    continue;
                }
                dir.remove_file(name).map_err(fail)?;
            }
            Step::Write(bytes) => {
                if let Some(problem) = dir.inherited_acl_problem().map_err(fail)? {
                    conflicts.push(format!("{}: {problem}; left for the steward", c.path));
                    continue;
                }
                let tmp = c.restore_staged.as_deref().unwrap_or_default();
                let perms = c.base_perms.as_ref().and_then(JournalPerms::perms);
                let base_label = c.base_label.as_deref().and_then(hex_decode);
                dir.create_carrying(tmp, bytes, perms, base_label.as_deref().map(|v| (label, v)))
                    .map_err(fail)?;
                let staged_id = dir.entry_id(tmp).map_err(fail)?;
                hook(Point::RestoreStaged { path: &c.path }).map_err(fail)?;
                let staged_intact = dir.entry_id(tmp).map_err(fail)? == staged_id
                    && (perms.is_none() || dir.perms(tmp).map_err(fail)? == perms)
                    && dir.label(tmp, label).map_err(fail)? == base_label
                    && hash_file(dir, tmp, bytes.len() as u64).map_err(fail)?
                        == Some(sha256_bytes(bytes));
                if !staged_intact || !unchanged(dir).map_err(fail)? {
                    conflicts.push(conflict());
                    continue;
                }
                dir.rename(tmp, name).map_err(fail)?;
            }
        }
        hook(Point::RecoverSync { path: &c.path }).map_err(fail)?;
        dir.sync().map_err(fail)?;
    }
    unexpected.extend(conflicts);
    Ok(unexpected)
}

fn discard_restore_staged(plan: &[(Dir, String, Step)], journal: &Journal) -> Result<()> {
    for (c, (dir, _, _)) in journal.changes.iter().zip(plan) {
        let Some(tmp) = &c.restore_staged else {
            continue;
        };
        let fail = |e: io::Error| io_err(Path::new(&c.path), e);
        match dir.remove_file(tmp) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(fail(e)),
        }
        dir.sync().map_err(fail)?;
    }
    Ok(())
}

pub fn reject(ctx: &Context, id: &str, now: &Zoned) -> Result<Proposal> {
    reject_with_hook(ctx, id, now, &mut |_| Ok(()))
}

pub fn reject_with_hook(
    ctx: &Context,
    id: &str,
    now: &Zoned,
    hook: &mut dyn FnMut(Point<'_>) -> io::Result<()>,
) -> Result<Proposal> {
    check_id(id)?;
    let root = open_root(ctx)?;
    let state = State::open_in(ctx, &root, false)?
        .ok_or_else(|| Error::Proposal(format!("no proposal {id}")))?;
    let _lock = state.lock()?;
    let identity = bind(ctx, &root, &state)?;
    journal_gate(&root, &state, &identity, now)?;
    let mut proposal = load_from(&state, id)?;
    if proposal.status != Status::Proposed {
        return Err(Error::Refused(format!(
            "proposal {id} is {}; only a proposed change can be rejected",
            proposal.status.as_str()
        )));
    }
    write_journal(
        &state,
        &Journal {
            proposal: id.to_string(),
            context: identity.id.clone(),
            root_dev: identity.root_dev,
            root_ino: identity.root_ino,
            phase: Phase::Rejected,
            backup: None,
            changes: Vec::new(),
        },
    )?;
    proposal.status = Status::Rejected;
    proposal.decided = Some(timestamp(now));
    save_record_hooked(&state, &proposal, hook)?;
    let archived = hook(Point::BeforeArchive)
        .map_err(|e| io_err(&state.path.join("archive"), e))
        .and_then(|()| archive(&state, &proposal));
    if let Err(e) = archived {
        return Err(Error::Refused(format!(
            "{id} was rejected, but archiving it failed ({e}); the journal records the rejection and the next review command finishes it"
        )));
    }
    remove_journal(&state, id)?;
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
    let root = open_root(ctx)?;
    let Some(state) = State::open_in(ctx, &root, false)? else {
        return Ok(out);
    };
    let _lock = state.lock()?;
    let identity = bind(ctx, &root, &state)?;
    journal_gate(&root, &state, &identity, now)?;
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
