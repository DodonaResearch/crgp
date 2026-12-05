use std::collections::BTreeMap;
use std::path::Path;

use crgp_core::amend::{self, Status, Store};
use crgp_core::check::check;
use crgp_core::paths::{resolve_existing, writable_target};
use crgp_core::{Context, Error, scaffold};
use jiff::ZonedDateTime;
use jiff::civil::Date;

fn today() -> Date {
    ZonedDateTime::now().date()
}

fn scaffolded() -> (tempfile::TempDir, Context) {
    let dir = tempfile::tempdir().unwrap();
    scaffold::init(dir.path(), false, today()).unwrap();
    let ctx = Context::open(dir.path()).unwrap();
    (dir, ctx)
}

fn working_copy(ctx: &Context) -> (tempfile::TempDir, BTreeMap<String, String>) {
    let dir = tempfile::tempdir().unwrap();
    let files = amend::scope_files(ctx, &ctx.root).unwrap();
    for (rel, text) in &files {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, files)
}

fn edit(dir: &Path, rel: &str, f: impl FnOnce(String) -> String) {
    let path = dir.join(rel);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, f(text)).unwrap();
}

fn validate_against_schema(record: &serde_json::Value) {
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../../../schema/proposal.schema.json")).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(record)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn init_then_check_passes_cleanly() {
    let (_dir, ctx) = scaffolded();
    let report = check(&ctx, today()).unwrap();
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert_eq!(report.measures.files, 5);
}

#[test]
fn init_refuses_to_overwrite_without_force() {
    let (dir, _ctx) = scaffolded();
    let err = scaffold::init(dir.path(), false, today()).unwrap_err();
    assert!(matches!(err, Error::Exists(_)));
    assert!(scaffold::init(dir.path(), true, today()).is_ok());
}

#[test]
fn templates_pass_a_strict_house_style() {
    let dir = tempfile::tempdir().unwrap();
    scaffold::init(dir.path(), false, today()).unwrap();
    let mut config = crgp_core::Config::load(dir.path()).unwrap();
    config.text.banned_chars = ["U+2012", "U+2013", "U+2014", "U+2015"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let ctx = Context::with_config(dir.path(), config).unwrap();
    let report = check(&ctx, today()).unwrap().strict();
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    for (rel, body) in scaffold::planned(today()) {
        assert!(!body.contains("<!--"), "{rel} holds an HTML comment");
    }
}

#[test]
fn propose_then_apply() {
    let (_dir, ctx) = scaffolded();
    let (work, _) = working_copy(&ctx);
    edit(work.path(), "ops/deployment.md", |t| {
        t.replace(
            "## Rolling back",
            "## Rolling back\n\nRun the previous release's pipeline again.",
        )
    });
    let now = ZonedDateTime::now();
    let desired = amend::scope_files(&ctx, work.path()).unwrap();
    let made = amend::propose(&ctx, &desired, Some("Record the rollback step."), &now).unwrap();
    let p = &made.proposal;
    assert_eq!(p.status, Status::Proposed);
    assert_eq!(p.files, vec!["ops/deployment.md".to_string()]);
    assert_eq!(p.added_lines, 2);
    assert_eq!(p.removed_lines, 0);
    assert!(made.check.ok());
    assert!(p.flags().is_empty(), "{:?}", p.flags());

    let store = Store::new(&ctx);
    let dir = store.proposals_dir();
    for name in [
        format!("{}.json", p.id),
        format!("{}.patch", p.id),
        format!("{}.md", p.id),
    ] {
        assert!(dir.join(&name).is_file(), "{name}");
    }
    let record: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join(format!("{}.json", p.id))).unwrap())
            .unwrap();
    validate_against_schema(&record);

    let before = std::fs::read_to_string(ctx.root.join("ops/deployment.md")).unwrap();
    assert!(!before.contains("previous release's pipeline"));
    let applied = amend::apply(&ctx, &p.id, &now).unwrap();
    let after = std::fs::read_to_string(ctx.root.join("ops/deployment.md")).unwrap();
    assert!(after.contains("Run the previous release's pipeline again."));
    let backup = applied.backup.unwrap();
    assert_eq!(
        std::fs::read_to_string(backup.join("ops/deployment.md")).unwrap(),
        before
    );
    let stored = store.load(&p.id).unwrap();
    assert_eq!(stored.status, Status::Applied);
    assert!(stored.decided.is_some());
    assert!(store.archive_dir().join(format!("{}.json", p.id)).is_file());
    validate_against_schema(&serde_json::to_value(&stored).unwrap());

    let again = amend::apply(&ctx, &p.id, &now).unwrap_err();
    assert!(matches!(again, Error::Refused(_)));
    assert!(check(&ctx, today()).unwrap().ok());
}

#[test]
fn new_files_and_deletions_round_trip() {
    let (_dir, ctx) = scaffolded();
    let (work, _) = working_copy(&ctx);
    edit(work.path(), "ops/dns.md", |_| {
        std::fs::read_to_string(ctx.root.join("ops/deployment.md"))
            .unwrap()
            .replace("Deployment", "DNS")
    });
    edit(work.path(), "OPERATIONS.md", |t| {
        t.replace(
            "| One project in depth |",
            "| Domains and DNS | [ops/dns.md](ops/dns.md) |\n| One project in depth |",
        )
    });
    let now = ZonedDateTime::now();
    let desired = amend::scope_files(&ctx, work.path()).unwrap();
    let made = amend::propose(&ctx, &desired, None, &now).unwrap();
    assert!(made.check.ok(), "{:?}", made.check.errors);
    assert!(
        made.proposal
            .summary
            .starts_with("Update OPERATIONS.md; add ops/dns.md")
    );
    amend::apply(&ctx, &made.proposal.id, &now).unwrap();
    assert!(ctx.root.join("ops/dns.md").is_file());
    assert!(check(&ctx, today()).unwrap().ok());
}

#[test]
fn apply_is_refused_when_the_result_fails_check() {
    let (_dir, ctx) = scaffolded();
    let (work, _) = working_copy(&ctx);
    edit(work.path(), "ops/orphan.md", |_| {
        std::fs::read_to_string(ctx.root.join("ops/deployment.md")).unwrap()
    });
    let now = ZonedDateTime::now();
    let desired = amend::scope_files(&ctx, work.path()).unwrap();
    let made = amend::propose(&ctx, &desired, Some("Add an unrouted topic."), &now).unwrap();
    assert!(!made.check.ok());
    assert!(
        made.proposal
            .flags()
            .iter()
            .any(|f| f.contains("fails check")),
        "{:?}",
        made.proposal.flags()
    );
    let err = amend::apply(&ctx, &made.proposal.id, &now).unwrap_err();
    match err {
        Error::Refused(msg) => assert!(msg.contains("no routing row"), "{msg}"),
        other => panic!("unexpected {other}"),
    }
    assert!(!ctx.root.join("ops/orphan.md").exists());
    assert_eq!(
        Store::new(&ctx).load(&made.proposal.id).unwrap().status,
        Status::Proposed
    );
    assert!(!Store::new(&ctx).backups_dir().exists());
}

#[test]
fn apply_is_refused_when_the_patch_no_longer_applies() {
    let (_dir, ctx) = scaffolded();
    let (work, _) = working_copy(&ctx);
    edit(work.path(), "ops/deployment.md", |t| {
        t.replace("## Releasing", "## Releasing\n\nTag from main.")
    });
    let now = ZonedDateTime::now();
    let desired = amend::scope_files(&ctx, work.path()).unwrap();
    let made = amend::propose(&ctx, &desired, Some("Tagging rule."), &now).unwrap();
    edit(&ctx.root, "ops/deployment.md", |t| {
        t.replace("## Releasing", "## Shipping")
    });
    let err = amend::apply(&ctx, &made.proposal.id, &now).unwrap_err();
    assert!(
        matches!(err, Error::Refused(ref m) if m.contains("no longer applies")),
        "{err}"
    );
}

#[test]
fn stalled_proposals_that_no_longer_apply_are_superseded() {
    let (_dir, ctx) = scaffolded();
    let store = Store::new(&ctx);
    let now = ZonedDateTime::now();
    let make = |marker: &str| {
        let (work, _) = working_copy(&ctx);
        edit(work.path(), "ops/deployment.md", |t| {
            t.replace("## Releasing", &format!("## Releasing\n\n{marker}"))
        });
        let desired = amend::scope_files(&ctx, work.path()).unwrap();
        amend::propose(&ctx, &desired, Some(marker), &now)
            .unwrap()
            .proposal
    };
    let stale = make("First note.");
    let fresh = make("Second note.");
    let old = now
        .checked_sub(jiff::SignedDuration::from_hours(24 * 4))
        .unwrap();
    for id in [&stale.id, &fresh.id] {
        let mut p = store.load(id).unwrap();
        p.date = amend::timestamp(&old);
        store.save(&p).unwrap();
    }
    assert!(amend::supersede_stalled(&ctx, &now).unwrap().is_empty());

    edit(&ctx.root, "ops/deployment.md", |t| {
        t.replace("## Releasing", "## Shipping")
    });
    let retired = amend::supersede_stalled(&ctx, &now).unwrap();
    assert_eq!(retired, vec![stale.id.clone(), fresh.id.clone()]);
    let p = store.load(&stale.id).unwrap();
    assert_eq!(p.status, Status::Superseded);
    assert!(p.decided.is_some());
    validate_against_schema(&serde_json::to_value(&p).unwrap());

    let recent = make_recent(&ctx, &now);
    edit(&ctx.root, "ops/deployment.md", |t| {
        t.replace("## Shipping", "## Sending")
    });
    assert!(amend::supersede_stalled(&ctx, &now).unwrap().is_empty());
    assert_eq!(store.load(&recent).unwrap().status, Status::Proposed);
}

fn make_recent(ctx: &Context, now: &ZonedDateTime) -> String {
    let (work, _) = working_copy(ctx);
    edit(work.path(), "ops/deployment.md", |t| {
        t.replace("## Shipping", "## Shipping\n\nRecent.")
    });
    let desired = amend::scope_files(ctx, work.path()).unwrap();
    amend::propose(ctx, &desired, Some("Recent."), now)
        .unwrap()
        .proposal
        .id
}

#[test]
fn rejecting_records_the_decision() {
    let (_dir, ctx) = scaffolded();
    let (work, _) = working_copy(&ctx);
    edit(work.path(), "ORCHESTRATE.md", |t| {
        format!("{t}\nOne more rule.\n")
    });
    let now = ZonedDateTime::now();
    let desired = amend::scope_files(&ctx, work.path()).unwrap();
    let made = amend::propose(&ctx, &desired, Some("Add a rule."), &now).unwrap();
    let p = amend::reject(&ctx, &made.proposal.id, &now).unwrap();
    assert_eq!(p.status, Status::Rejected);
    assert!(amend::apply(&ctx, &p.id, &now).is_err());
    assert!(
        !std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md"))
            .unwrap()
            .contains("One more rule.")
    );
}

#[test]
fn proposals_without_changes_are_refused() {
    let (_dir, ctx) = scaffolded();
    let desired = amend::scope_files(&ctx, &ctx.root).unwrap();
    assert!(amend::propose(&ctx, &desired, None, &ZonedDateTime::now()).is_err());
}

#[test]
fn replacements_outside_the_context_are_refused() {
    let (_dir, ctx) = scaffolded();
    for bad in [
        "../escape.md",
        "/etc/passwd",
        "ops/../../escape.md",
        "README.md",
        ".crgp/proposals/x.json",
        "crgp.toml",
    ] {
        let replacements = vec![(bad.to_string(), "x\n".to_string())];
        assert!(
            amend::with_replacements(&ctx, &replacements).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn reads_reject_traversal_and_escaping_symlinks() {
    let (dir, ctx) = scaffolded();
    assert!(resolve_existing(&ctx, "ops/deployment.md").is_ok());
    assert!(resolve_existing(&ctx, "OPERATIONS.md").is_ok());
    for bad in [
        "../x.md",
        "/etc/passwd",
        "ops/../../x.md",
        "~/x.md",
        "crgp.toml",
        "AGENTS.md",
        "ops/missing.md",
    ] {
        assert!(resolve_existing(&ctx, bad).is_err(), "{bad}");
    }
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret.md"), "secret").unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(
            outside.path().join("secret.md"),
            dir.path().join("ops/leak.md"),
        )
        .unwrap();
        std::os::unix::fs::symlink(
            dir.path().join("crgp.toml"),
            dir.path().join("ops/inside.md"),
        )
        .unwrap();
        assert!(resolve_existing(&ctx, "ops/leak.md").is_err());
        assert!(resolve_existing(&ctx, "ops/inside.md").is_err());
        assert!(writable_target(&ctx, "ops/leak.md").is_err());
    }
}
