use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::LazyLock;

use jiff::civil::Date;
use regex::Regex;
use serde::Serialize;
use serde_json::Value;

use crate::config::{Context, Limits};
use crate::error::Result;
use crate::frontmatter;
use crate::fsx;
use crate::model::Kind;
use crate::routing::{self, Routing, lexical};
use crate::snapshot::{Snapshot, open_root};
use crate::text::{code_point, split_lines, thousands, tokens};

const SLUG: &str = r"[a-z0-9]+(?:-[a-z0-9]+)*";
const OPTIONAL: [&str; 2] = ["verified_note", "repos"];

static SECRET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)sk-(ant-)?[A-Za-z0-9_-]{16,}|gh[pousr]_[A-Za-z0-9]{20,}|AKIA[0-9A-Z]{16}|",
        r"BEGIN [A-Z ]*PRIVATE KEY|(password|secret|token|api[_-]?key)[^|\n]{0,6}[:=] *[A-Za-z0-9/+_-]{24,}"
    ))
    .expect("secret pattern")
});
static LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\]\(([^)\s]+)\)").expect("link pattern"));
static SCHEME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z]+:").expect("scheme"));
static DATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$").expect("date pattern"));

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Measures {
    pub index_lines: usize,
    pub index_tokens: usize,
    pub task_load_max_tokens: usize,
    pub task_load_max_route: Option<String>,
    pub routes_over_budget: usize,
    pub files: usize,
    pub files_with_frontmatter: usize,
    pub standing_files: usize,
    pub stale_files: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub measures: Measures,
    pub limits: Limits,
    #[serde(skip)]
    pub loads: Vec<(String, usize)>,
    #[serde(skip)]
    pub oldest_days: Option<i64>,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }

    pub fn strict(mut self) -> Report {
        let warnings = std::mem::take(&mut self.warnings);
        self.errors.extend(warnings);
        self
    }
}

pub fn secret_pattern() -> &'static Regex {
    &SECRET
}

pub fn today() -> Date {
    jiff::ZonedDateTime::now().date()
}

pub fn check(ctx: &Context, today: Date) -> Result<Report> {
    let root = open_root(ctx)?;
    let snap = Snapshot::take_from(ctx, &root)?;
    let exists = |rel: &str| fsx::kind_rel(&root, rel).is_some();
    Ok(check_snapshot(ctx, &snap, today, &exists))
}

pub fn overlay_exists<'a>(
    ctx: &'a Context,
    snap: &'a Snapshot,
    real: &'a dyn Fn(&str) -> bool,
) -> impl Fn(&str) -> bool + 'a {
    move |rel: &str| {
        if snap.contains(rel) || snap.has_dir(rel) {
            return true;
        }
        if ctx.in_scope(rel) || ctx.root_files().contains(&rel) {
            return false;
        }
        real(rel)
    }
}

struct Rules {
    topic: Regex,
    project: Regex,
    archive: Regex,
}

impl Rules {
    fn new(ctx: &Context) -> Rules {
        let topics = regex::escape(ctx.topics_dir());
        let projects = regex::escape(ctx.projects_dir());
        let archive = regex::escape(ctx.archive_dir());
        Rules {
            topic: Regex::new(&format!(r"^{topics}/{SLUG}\.md$")).expect("topic rule"),
            project: Regex::new(&format!(r"^{projects}/(?:{SLUG}|README)\.md$"))
                .expect("project rule"),
            archive: Regex::new(&format!(
                r"^{archive}/[a-z0-9-]*[0-9]{{4}}-[0-9]{{2}}-[0-9]{{2}}[a-z0-9-]*\.md$"
            ))
            .expect("archive rule"),
        }
    }

    fn for_kind(&self, kind: Kind) -> &Regex {
        match kind {
            Kind::Archive => &self.archive,
            Kind::Project | Kind::Readme => &self.project,
            _ => &self.topic,
        }
    }
}

fn required(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Topic | Kind::Project => &["title", "kind", "purpose", "routes", "last_verified"],
        Kind::Readme | Kind::Archive => &["title", "kind", "purpose", "last_verified"],
        Kind::Index | Kind::Orchestration => &[],
    }
}

fn naming_kind(kind: Kind) -> &'static str {
    match kind {
        Kind::Readme => "project",
        other => other.as_str(),
    }
}

fn link_target(rel: &str, target: &str) -> Option<String> {
    let path = target.split('#').next().unwrap_or("");
    let parent = match rel.rsplit_once('/') {
        Some((dir, _)) => dir,
        None => "",
    };
    if path.is_empty() {
        return (!parent.is_empty()).then(|| parent.to_string());
    }
    if parent.is_empty() {
        lexical(path)
    } else {
        lexical(&format!("{parent}/{path}"))
    }
}

pub fn routing_of(ctx: &Context, snap: &Snapshot) -> Routing {
    let index = snap.text(ctx.index()).unwrap_or("");
    let is_file = |rel: &str| snap.text(rel).is_some();
    routing::parse(ctx, index, &is_file)
}

pub fn check_snapshot(
    ctx: &Context,
    snap: &Snapshot,
    today: Date,
    exists: &dyn Fn(&str) -> bool,
) -> Report {
    let limits = ctx.config.limits.clone();
    let rules = Rules::new(ctx);
    let roots = ctx.root_files();
    let mut errors: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut files: Vec<(String, String)> = Vec::new();

    for entry in &snap.entries {
        let rel = &entry.rel;
        let is_root = roots.contains(&rel.as_str());
        if !is_root {
            if rel.contains(".conflict-") {
                errors.push(format!("{rel}: unresolved distribution conflict copy"));
                continue;
            }
            let kind = ctx.kind_of(rel).unwrap_or(Kind::Topic);
            let rule = rules.for_kind(kind);
            if entry.content.is_ok() && !rule.is_match(rel) {
                errors.push(format!(
                    "{rel}: name breaks the {} naming rule ({})",
                    naming_kind(kind),
                    rule.as_str()
                ));
                continue;
            }
        }
        match &entry.content {
            Ok(text) => files.push((rel.clone(), text.clone())),
            Err(problem) => errors.push(format!("{rel}: {problem}")),
        }
    }
    for rel in &snap.missing {
        errors.push(format!("{rel}: missing"));
    }
    for name in &snap.root_conflicts {
        errors.push(format!("{name}: unresolved distribution conflict copy"));
    }

    let banned = ctx.banned_chars();
    let mut meta: Vec<(String, Kind, Option<i64>)> = Vec::new();
    for (rel, text) in &files {
        for (i, line) in split_lines(text).into_iter().enumerate() {
            let n = i + 1;
            let mut found: Vec<char> = line.chars().filter(|c| banned.contains(c)).collect();
            found.sort_unstable();
            found.dedup();
            if !found.is_empty() {
                let points: Vec<String> = found.into_iter().map(code_point).collect();
                errors.push(format!("{rel}:{n}: banned character {}", points.join(", ")));
            }
            if SECRET.is_match(line) {
                errors.push(format!("{rel}:{n}: looks like a secret value"));
            }
        }
        for target in links(text) {
            if SCHEME.is_match(target) || target.starts_with('#') {
                continue;
            }
            let path = target.split('#').next().unwrap_or("");
            if path.starts_with('~') || path.starts_with('/') {
                continue;
            }
            match link_target(rel, target) {
                Some(dest) if !exists(&dest) => {
                    errors.push(format!("{rel}: broken link {target}"));
                }
                _ => {}
            }
        }
        let kind = ctx.kind_of(rel).unwrap_or(Kind::Topic);
        if !kind.has_frontmatter() {
            continue;
        }
        let fm = match frontmatter::parse(text) {
            Ok((fm, _)) => fm,
            Err(e) => {
                errors.push(format!("{rel}: frontmatter: {e}"));
                continue;
            }
        };
        let req = required(kind);
        for key in req {
            if !fm.contains_key(*key) {
                errors.push(format!("{rel}: frontmatter: missing {key}"));
            }
        }
        for key in fm.keys() {
            if !req.contains(&key.as_str()) && !OPTIONAL.contains(&key.as_str()) {
                errors.push(format!("{rel}: frontmatter: unknown key {key}"));
            }
        }
        if let Some(k) = fm.get("kind")
            && k.as_str() != Some(kind.as_str())
        {
            errors.push(format!(
                "{rel}: frontmatter: kind {} but the folder says '{}'",
                python_repr(k),
                kind.as_str()
            ));
        }
        for key in ["routes", "repos"] {
            if let Some(v) = fm.get(key)
                && !is_string_list(v)
            {
                errors.push(format!(
                    "{rel}: frontmatter: {key} must be a non-empty list of strings"
                ));
            }
        }
        for key in ["title", "purpose", "verified_note"] {
            if let Some(v) = fm.get(key)
                && !v.as_str().is_some_and(|s| !s.trim().is_empty())
            {
                errors.push(format!(
                    "{rel}: frontmatter: {key} must be a non-empty string"
                ));
            }
        }
        let mut age = None;
        match fm.get("last_verified").and_then(parse_date) {
            Some(lv) => {
                if lv > today {
                    errors.push(format!(
                        "{rel}: frontmatter: last_verified {lv} is in the future"
                    ));
                }
                let days = (today - lv).get_days() as i64;
                if days > limits.freshness_days && kind != Kind::Archive {
                    warnings.push(format!(
                        "{rel}: last verified {lv} ({days} days ago, window {})",
                        limits.freshness_days
                    ));
                }
                age = Some(days);
            }
            None => {
                if fm.contains_key("last_verified") {
                    errors.push(format!(
                        "{rel}: frontmatter: last_verified must be YYYY-MM-DD"
                    ));
                }
            }
        }
        meta.push((rel.clone(), kind, age));
    }

    let index_rel = ctx.index();
    let index = files
        .iter()
        .find(|(r, _)| r == index_rel)
        .map(|(_, t)| t.as_str())
        .unwrap_or("");
    let texts: BTreeMap<&str, &str> = files
        .iter()
        .map(|(r, t)| (r.as_str(), t.as_str()))
        .collect();
    let is_file = |rel: &str| texts.contains_key(rel);
    let routing = routing::parse(ctx, index, &is_file);
    if !index.is_empty() && !routing.has_table() {
        errors.push(format!(
            "{index_rel}: no routing table (a Markdown table whose rows name context files)"
        ));
    }
    let mut linked: BTreeSet<String> = BTreeSet::new();
    for (rel, text) in &files {
        for target in links(text) {
            if let Some(dest) = link_target(rel, target)
                && dest != *rel
            {
                linked.insert(dest);
            }
        }
    }

    for (rel, _) in &files {
        match ctx.kind_of(rel) {
            Some(Kind::Topic) if !routing.routes(rel) => {
                errors.push(format!("{rel}: no routing row in {index_rel}"));
            }
            Some(Kind::Project) => {
                let stem = Path::new(rel)
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if !index.contains(&format!("`{stem}`")) && !routing.routes(rel) {
                    errors.push(format!(
                        "{rel}: not listed among the project files in {index_rel}"
                    ));
                }
            }
            Some(Kind::Archive) if !linked.contains(rel) => {
                errors.push(format!(
                    "{rel}: archive record that no context file links to"
                ));
            }
            _ => {}
        }
    }

    let cpt = limits.chars_per_token;
    let index_tokens = tokens(index, cpt);
    let loads: Vec<(String, usize)> = routing
        .rows
        .iter()
        .map(|row| {
            let total = index_tokens
                + row
                    .files
                    .iter()
                    .map(|f| tokens(texts[f.as_str()], cpt))
                    .sum::<usize>();
            (row.label(), total)
        })
        .fold(Vec::new(), |mut acc, (label, total)| {
            if !acc.iter().any(|(l, _)| *l == label) {
                acc.push((label, total));
            }
            acc
        });
    let mut sorted = loads.clone();
    sorted.sort();
    for (r, t) in &sorted {
        if *t > limits.task_load_tokens {
            warnings.push(format!(
                "{r}: task load {} tokens (index plus the row's files) over the {} budget",
                thousands(*t),
                thousands(limits.task_load_tokens)
            ));
        }
    }
    let index_lines = split_lines(index).len();
    if index_lines > limits.index_lines {
        warnings.push(format!(
            "{index_rel}: {index_lines} lines, limit {}",
            limits.index_lines
        ));
    }

    let mut max_route: Option<(&str, usize)> = None;
    for (r, t) in &loads {
        if max_route.is_none_or(|(_, best)| *t > best) {
            max_route = Some((r.as_str(), *t));
        }
    }
    let standing: Vec<i64> = meta
        .iter()
        .filter(|(_, k, _)| *k != Kind::Archive)
        .filter_map(|(_, _, a)| *a)
        .collect();
    let measures = Measures {
        index_lines,
        index_tokens,
        task_load_max_tokens: max_route.map(|(_, t)| t).unwrap_or(index_tokens),
        task_load_max_route: max_route.map(|(r, _)| r.to_string()),
        routes_over_budget: loads
            .iter()
            .filter(|(_, t)| *t > limits.task_load_tokens)
            .count(),
        files: files.len(),
        files_with_frontmatter: meta.len(),
        standing_files: standing.len(),
        stale_files: standing
            .iter()
            .filter(|a| **a > limits.freshness_days)
            .count(),
    };
    Report {
        errors,
        warnings,
        measures,
        limits,
        loads,
        oldest_days: standing.iter().copied().max(),
    }
}

fn links(text: &str) -> impl Iterator<Item = &str> {
    LINK.captures_iter(text)
        .filter_map(|c| c.get(1).map(|m| m.as_str()))
}

fn parse_date(value: &Value) -> Option<Date> {
    let s = value.as_str()?;
    if !DATE.is_match(s) {
        return None;
    }
    s.parse::<Date>().ok()
}

fn is_string_list(value: &Value) -> bool {
    match value {
        Value::Array(items) => {
            !items.is_empty()
                && items
                    .iter()
                    .all(|x| x.as_str().is_some_and(|s| !s.is_empty()))
        }
        _ => false,
    }
}

fn python_repr(value: &Value) -> String {
    match value {
        Value::String(s) => format!("'{s}'"),
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use std::path::Path;

    const TODAY: &str = "2026-12-05";

    fn today() -> Date {
        TODAY.parse().unwrap()
    }

    fn write(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn topic(title: &str, verified: &str) -> String {
        format!(
            "---\ntitle: \"{title}\"\nkind: \"topic\"\npurpose: \"Facts about {title}.\"\nroutes: [\"{title}\"]\nlast_verified: \"{verified}\"\n---\n\n# {title}\n\nIndex: [OPERATIONS.md](../OPERATIONS.md).\n"
        )
    }

    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(
            root,
            "OPERATIONS.md",
            "# Index\n\n| Task | Open |\n|---|---|\n| Deploying | [ops/deploy.md](ops/deploy.md) |\n| Projects | [ops/projects/README.md](ops/projects/README.md) |\n\nProject files: `billing`.\n\nArchive: [audit](ops/archive/2026-01-01-audit.md).\n",
        );
        write(
            root,
            "ORCHESTRATE.md",
            "# Conduct\n\nSee [the index](OPERATIONS.md).\n",
        );
        write(root, "ops/deploy.md", &topic("deploy", "2026-12-01"));
        write(
            root,
            "ops/projects/README.md",
            "---\ntitle: \"Projects\"\nkind: \"readme\"\npurpose: \"Project index.\"\nlast_verified: \"2026-12-01\"\n---\n\n# Projects\n",
        );
        write(
            root,
            "ops/projects/billing.md",
            "---\ntitle: \"Billing\"\nkind: \"project\"\npurpose: \"Billing service.\"\nroutes: [\"billing\"]\nlast_verified: \"2026-12-01\"\nrepos: [\"billing\"]\n---\n\n# Billing\n",
        );
        write(
            root,
            "ops/archive/2026-01-01-audit.md",
            "---\ntitle: \"Audit\"\nkind: \"archive\"\npurpose: \"An old audit.\"\nlast_verified: \"2026-01-01\"\n---\n\n# Audit\n",
        );
        dir
    }

    fn run(root: &Path) -> Report {
        run_with(root, Config::default())
    }

    fn run_with(root: &Path, config: Config) -> Report {
        let ctx = Context::with_config(root, config).unwrap();
        check(&ctx, today()).unwrap()
    }

    fn has(list: &[String], needle: &str) -> bool {
        list.iter().any(|e| e.contains(needle))
    }

    #[test]
    fn a_conforming_context_passes() {
        let dir = fixture();
        let report = run(dir.path());
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    }

    #[test]
    fn measures_follow_the_files() {
        let dir = fixture();
        let report = run(dir.path());
        let index = std::fs::read_to_string(dir.path().join("OPERATIONS.md")).unwrap();
        let deploy = std::fs::read_to_string(dir.path().join("ops/deploy.md")).unwrap();
        let m = &report.measures;
        assert_eq!(m.index_lines, index.lines().count());
        assert_eq!(m.index_tokens, index.chars().count().div_ceil(4));
        assert_eq!(
            m.task_load_max_tokens,
            m.index_tokens + deploy.chars().count().div_ceil(4)
        );
        assert_eq!(m.task_load_max_route.as_deref(), Some("ops/deploy.md"));
        assert_eq!(m.routes_over_budget, 0);
        assert_eq!(m.files, 6);
        assert_eq!(m.files_with_frontmatter, 4);
        assert_eq!(m.standing_files, 3);
        assert_eq!(m.stale_files, 0);
    }

    #[test]
    fn naming_rules_are_enforced() {
        let dir = fixture();
        write(dir.path(), "ops/Bad_Name.md", &topic("bad", "2026-12-01"));
        write(dir.path(), "ops/notes.txt", "x");
        write(dir.path(), "ops/archive/undated.md", "x");
        write(
            dir.path(),
            "ops/archive/\u{0663}\u{0663}\u{0663}\u{0663}-01-01-arabic.md",
            "x",
        );
        let report = run(dir.path());
        assert!(has(
            &report.errors,
            "ops/Bad_Name.md: name breaks the topic naming rule"
        ));
        assert!(has(
            &report.errors,
            "ops/notes.txt: name breaks the topic naming rule"
        ));
        assert!(has(
            &report.errors,
            "ops/archive/undated.md: name breaks the archive naming rule"
        ));
        assert!(has(
            &report.errors,
            "-01-01-arabic.md: name breaks the archive naming rule"
        ));
    }

    #[test]
    fn conflict_copies_are_errors() {
        let dir = fixture();
        write(dir.path(), "ops/deploy.md.conflict-node-2026-12-01", "x");
        let report = run(dir.path());
        assert!(has(&report.errors, "unresolved distribution conflict copy"));
    }

    #[test]
    fn conflict_copies_beside_the_index_are_errors() {
        let dir = fixture();
        write(dir.path(), "OPERATIONS.md.conflict-laptop-2026-12-05", "x");
        let report = run(dir.path());
        assert!(has(
            &report.errors,
            "OPERATIONS.md.conflict-laptop-2026-12-05: unresolved distribution conflict copy"
        ));
    }

    #[test]
    fn an_archive_record_that_links_only_to_itself_is_unlinked() {
        let dir = fixture();
        write(
            dir.path(),
            "ops/archive/2026-02-02-self.md",
            "---\ntitle: \"Self\"\nkind: \"archive\"\npurpose: \"Self.\"\nlast_verified: \"2026-02-02\"\n---\n\n[me](2026-02-02-self.md)\n",
        );
        let report = run(dir.path());
        assert!(has(
            &report.errors,
            "ops/archive/2026-02-02-self.md: archive record that no context file links to"
        ));
    }

    #[test]
    fn missing_root_files_are_errors() {
        let dir = fixture();
        std::fs::remove_file(dir.path().join("ORCHESTRATE.md")).unwrap();
        let report = run(dir.path());
        assert!(has(&report.errors, "ORCHESTRATE.md: missing"));
    }

    #[test]
    fn banned_characters_follow_the_house_rule() {
        let dir = fixture();
        write(
            dir.path(),
            "ORCHESTRATE.md",
            "# Conduct\n\nOne \u{2014} two.\n",
        );
        assert!(run(dir.path()).errors.is_empty());
        let mut config = Config::default();
        config.text.banned_chars = vec!["U+2014".into()];
        let report = run_with(dir.path(), config);
        assert!(has(
            &report.errors,
            "ORCHESTRATE.md:3: banned character U+2014"
        ));
    }

    #[test]
    fn likely_secrets_are_errors() {
        let dir = fixture();
        write(
            dir.path(),
            "ORCHESTRATE.md",
            "# Conduct\n\napi_key = abcdefghijklmnopqrstuvwxyz0123\n",
        );
        let report = run(dir.path());
        assert!(has(
            &report.errors,
            "ORCHESTRATE.md:3: looks like a secret value"
        ));
    }

    #[test]
    fn broken_relative_links_are_errors() {
        let dir = fixture();
        write(
            dir.path(),
            "ORCHESTRATE.md",
            "# Conduct\n\n[gone](ops/gone.md) [mail](mailto:team@example.org) [anchor](#top) [home](~/x.md) [ok](ops/deploy.md#x)\n",
        );
        let report = run(dir.path());
        assert_eq!(
            report.errors,
            vec!["ORCHESTRATE.md: broken link ops/gone.md".to_string()]
        );
    }

    #[test]
    fn frontmatter_problems_are_errors() {
        let dir = fixture();
        write(dir.path(), "ops/deploy.md", "# Deploy\n");
        let report = run(dir.path());
        assert!(has(
            &report.errors,
            "ops/deploy.md: frontmatter: no frontmatter block"
        ));

        write(
            dir.path(),
            "ops/deploy.md",
            "---\ntitle: \"\"\nkind: \"project\"\nroutes: \"deploy\"\nlast_verified: \"5 Dec\"\nowner: \"x\"\n---\n",
        );
        let report = run(dir.path());
        for needle in [
            "ops/deploy.md: frontmatter: missing purpose",
            "ops/deploy.md: frontmatter: unknown key owner",
            "ops/deploy.md: frontmatter: kind 'project' but the folder says 'topic'",
            "ops/deploy.md: frontmatter: routes must be a non-empty list of strings",
            "ops/deploy.md: frontmatter: title must be a non-empty string",
            "ops/deploy.md: frontmatter: last_verified must be YYYY-MM-DD",
        ] {
            assert!(has(&report.errors, needle), "{needle}: {:?}", report.errors);
        }
    }

    #[test]
    fn future_verification_dates_are_errors() {
        let dir = fixture();
        write(dir.path(), "ops/deploy.md", &topic("deploy", "2027-01-01"));
        let report = run(dir.path());
        assert!(has(
            &report.errors,
            "last_verified 2027-01-01 is in the future"
        ));
    }

    #[test]
    fn stale_files_are_warnings_but_archives_are_not() {
        let dir = fixture();
        write(dir.path(), "ops/deploy.md", &topic("deploy", "2026-07-30"));
        let report = run(dir.path());
        assert!(report.errors.is_empty());
        assert_eq!(
            report.warnings,
            vec!["ops/deploy.md: last verified 2026-07-30 (128 days ago, window 90)".to_string()]
        );
        assert_eq!(report.measures.stale_files, 1);
        let strict = report.strict();
        assert_eq!(strict.errors.len(), 1);
        assert!(strict.warnings.is_empty());
    }

    #[test]
    fn topics_need_a_routing_row() {
        let dir = fixture();
        write(dir.path(), "ops/dns.md", &topic("dns", "2026-12-01"));
        let report = run(dir.path());
        assert!(has(
            &report.errors,
            "ops/dns.md: no routing row in OPERATIONS.md"
        ));
    }

    #[test]
    fn projects_must_be_listed() {
        let dir = fixture();
        std::fs::rename(
            dir.path().join("ops/projects/billing.md"),
            dir.path().join("ops/projects/payroll.md"),
        )
        .unwrap();
        let report = run(dir.path());
        assert!(has(
            &report.errors,
            "ops/projects/payroll.md: not listed among the project files in OPERATIONS.md"
        ));
    }

    #[test]
    fn archive_records_must_be_linked() {
        let dir = fixture();
        write(
            dir.path(),
            "ops/archive/2026-02-02-run.md",
            "---\ntitle: \"Run\"\nkind: \"archive\"\npurpose: \"A run.\"\nlast_verified: \"2026-02-02\"\n---\n",
        );
        let report = run(dir.path());
        assert!(has(
            &report.errors,
            "ops/archive/2026-02-02-run.md: archive record that no context file links to"
        ));
    }

    #[test]
    fn limits_produce_warnings() {
        let dir = fixture();
        let mut config = Config::default();
        config.limits.index_lines = 3;
        config.limits.task_load_tokens = 10;
        let report = run_with(dir.path(), config);
        assert!(has(&report.warnings, "OPERATIONS.md: "));
        assert!(has(&report.warnings, "lines, limit 3"));
        assert!(has(&report.warnings, "ops/deploy.md: task load"));
        assert!(has(&report.warnings, "over the 10 budget"));
        assert_eq!(report.measures.routes_over_budget, 2);
        assert!(report.errors.is_empty());
    }

    #[test]
    fn an_index_without_a_routing_table_fails() {
        let dir = fixture();
        write(
            dir.path(),
            "OPERATIONS.md",
            "# Index\n\nDeploying: [ops/deploy.md](ops/deploy.md).\n\nProject files: `billing`.\n\nArchive: [audit](ops/archive/2026-01-01-audit.md).\n",
        );
        let report = run(dir.path());
        assert!(has(&report.errors, "OPERATIONS.md: no routing table"));
        assert!(has(&report.errors, "ops/deploy.md: no routing row"));
    }

    #[test]
    fn plain_paths_route_and_rows_sum_their_files() {
        let dir = fixture();
        write(dir.path(), "ops/dns.md", &topic("dns", "2026-12-01"));
        write(
            dir.path(),
            "OPERATIONS.md",
            "# Index\n\n| Task | Open |\n|---|---|\n| Deploying | ops/deploy.md, then ops/dns.md |\n| Projects | [ops/projects/README.md](ops/projects/README.md) |\n\nProject files: `billing`.\n\nArchive: [audit](ops/archive/2026-01-01-audit.md).\n",
        );
        let report = run(dir.path());
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let m = &report.measures;
        let t = |rel: &str| {
            std::fs::read_to_string(dir.path().join(rel))
                .unwrap()
                .chars()
                .count()
                .div_ceil(4)
        };
        assert_eq!(
            m.task_load_max_route.as_deref(),
            Some("ops/deploy.md + ops/dns.md")
        );
        assert_eq!(
            m.task_load_max_tokens,
            m.index_tokens + t("ops/deploy.md") + t("ops/dns.md")
        );
    }

    #[test]
    fn symlinks_bad_encoding_and_oversized_files_are_errors() {
        let dir = fixture();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("x.md"), topic("x", "2026-12-01")).unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("x.md"),
            dir.path().join("ops/linked.md"),
        )
        .unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("ops/linked-dir")).unwrap();
        std::fs::write(dir.path().join("ops/latin.md"), b"caf\xe9\n").unwrap();
        std::fs::write(dir.path().join("ops/huge.md"), vec![b'a'; 2048]).unwrap();
        let mut config = Config::default();
        config.limits.max_file_bytes = 1024;
        let report = run_with(dir.path(), config);
        assert!(has(&report.errors, "ops/linked.md: is a symbolic link"));
        assert!(has(&report.errors, "ops/linked-dir: is a symbolic link"));
        assert!(has(&report.errors, "ops/latin.md: is not valid UTF-8"));
        assert!(has(
            &report.errors,
            "ops/huge.md: is larger than the 1024 byte limit"
        ));
        assert_eq!(report.measures.files, 6);
    }

    #[test]
    fn state_overlapping_a_scope_is_refused_at_setup() {
        let dir = fixture();
        for state in ["ops/.state", ".", "ops"] {
            let config = Config {
                state: state.into(),
                ..Config::default()
            };
            assert!(Context::with_config(dir.path(), config).is_err(), "{state}");
        }
    }

    #[test]
    fn layout_follows_the_configuration() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(
            root,
            "INDEX.md",
            "# Index\n\n| Task | Open |\n|---|---|\n| Deploy | [topics/deploy.md](topics/deploy.md) |\n",
        );
        write(
            root,
            "topics/deploy.md",
            &topic("deploy", "2026-12-01").replace("../OPERATIONS.md", "../INDEX.md"),
        );
        let config = Config {
            index: "INDEX.md".into(),
            orchestration: String::new(),
            topics: "topics".into(),
            projects: "topics/projects".into(),
            archive: "records".into(),
            ..Config::default()
        };
        let report = run_with(root, config);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.measures.files, 2);
    }
}
