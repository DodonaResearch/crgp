use std::path::Path;
use std::sync::Arc;

use crgp_core::amend::{self, Point, Status, Store};
use crgp_core::check::check;
use crgp_core::model::read_context_file;
use crgp_core::{Config, Context, Error, scaffold};
use jiff::ZonedDateTime;
use jiff::civil::Date;

fn today() -> Date {
    ZonedDateTime::now().date()
}

fn now() -> ZonedDateTime {
    ZonedDateTime::now()
}

fn scaffolded() -> (tempfile::TempDir, Context) {
    let dir = tempfile::tempdir().unwrap();
    scaffold::init(dir.path(), false, today()).unwrap();
    let ctx = Context::open(dir.path()).unwrap();
    (dir, ctx)
}

fn with_limits(ctx: &Context, f: impl FnOnce(&mut Config)) -> Context {
    let mut config = ctx.config.clone();
    f(&mut config);
    Context::with_config(&ctx.root, config).unwrap()
}

fn copy_tree(from: &Path, to: &Path) {
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if name == ".crgp" {
            continue;
        }
        let dest = to.join(&name);
        if path.is_dir() {
            std::fs::create_dir_all(&dest).unwrap();
            copy_tree(&path, &dest);
        } else {
            std::fs::copy(&path, &dest).unwrap();
        }
    }
}

fn working_copy(ctx: &Context) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy_tree(&ctx.root, dir.path());
    dir
}

fn edit(dir: &Path, rel: &str, f: impl FnOnce(String) -> String) {
    let path = dir.join(rel);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, f(text)).unwrap();
}

fn propose_edit(
    ctx: &Context,
    rel: &str,
    summary: &str,
    f: impl FnOnce(String) -> String,
) -> amend::Proposed {
    let current = read_context_file(ctx, rel).unwrap_or_default();
    amend::propose_replacements(ctx, &[(rel.to_string(), f(current))], Some(summary), &now())
        .unwrap()
}

fn add_after(marker: &'static str, line: &'static str) -> impl FnOnce(String) -> String {
    move |t| t.replace(marker, &format!("{marker}\n\n{line}"))
}

fn record_path(ctx: &Context, id: &str, ext: &str) -> std::path::PathBuf {
    ctx.state_dir()
        .join("proposals")
        .join(id)
        .join(format!("{id}.{ext}"))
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
    let (dir, ctx) = scaffolded();
    let strict = with_limits(&ctx, |c| {
        c.text.banned_chars = ["U+2012", "U+2013", "U+2014", "U+2015"]
            .iter()
            .map(|s| s.to_string())
            .collect();
    });
    let report = check(&strict, today()).unwrap().strict();
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    for (rel, body) in scaffold::planned(today()) {
        assert!(!body.contains("<!--"), "{rel} holds an HTML comment");
    }
    drop(dir);
}

#[test]
fn propose_from_a_working_copy_then_apply() {
    let (_dir, ctx) = scaffolded();
    let work = working_copy(&ctx);
    edit(
        work.path(),
        "ops/deployment.md",
        add_after(
            "## Rolling back",
            "Run the previous release's pipeline again.",
        ),
    );
    let made =
        amend::propose_from_dir(&ctx, work.path(), Some("Record the rollback step."), &now())
            .unwrap();
    let p = &made.proposal;
    assert_eq!(p.status, Status::Proposed);
    assert_eq!(p.files, vec!["ops/deployment.md".to_string()]);
    assert_eq!((p.added_lines, p.removed_lines), (2, 0));
    assert!(made.check.ok());
    assert!(p.flags().is_empty(), "{:?}", p.flags());
    for ext in ["json", "patch", "md", "bases.json"] {
        assert!(record_path(&ctx, &p.id, ext).is_file(), "{ext}");
    }
    let record: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(record_path(&ctx, &p.id, "json")).unwrap())
            .unwrap();
    validate_against_schema(&record);

    let before = std::fs::read_to_string(ctx.root.join("ops/deployment.md")).unwrap();
    let applied = amend::apply(&ctx, &p.id, &now()).unwrap();
    let after = std::fs::read_to_string(ctx.root.join("ops/deployment.md")).unwrap();
    assert!(after.contains("Run the previous release's pipeline again."));
    let backup = applied.backup.unwrap();
    assert_eq!(
        std::fs::read_to_string(backup.join("ops/deployment.md")).unwrap(),
        before
    );
    let store = Store::new(&ctx);
    let stored = store.load(&p.id).unwrap();
    assert_eq!(stored.status, Status::Applied);
    assert!(stored.decided.is_some());
    assert!(
        store
            .archive_dir()
            .join(&p.id)
            .join(format!("{}.json", p.id))
            .is_file()
    );
    validate_against_schema(&serde_json::to_value(&stored).unwrap());
    assert!(matches!(
        amend::apply(&ctx, &p.id, &now()),
        Err(Error::Refused(_))
    ));
    assert!(check(&ctx, today()).unwrap().ok());
    let leftovers: Vec<String> = std::fs::read_dir(ctx.root.join("ops"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(".crgp"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn new_files_round_trip() {
    let (_dir, ctx) = scaffolded();
    let work = working_copy(&ctx);
    let topic = std::fs::read_to_string(ctx.root.join("ops/deployment.md"))
        .unwrap()
        .replace("Deployment", "DNS");
    edit(work.path(), "ops/dns.md", |_| topic);
    edit(work.path(), "OPERATIONS.md", |t| {
        t.replace(
            "| One project in depth |",
            "| Domains and DNS | ops/dns.md |\n| One project in depth |",
        )
    });
    let made = amend::propose_from_dir(&ctx, work.path(), None, &now()).unwrap();
    assert!(made.check.ok(), "{:?}", made.check.errors);
    assert!(
        made.proposal
            .summary
            .starts_with("Update OPERATIONS.md; add ops/dns.md")
    );
    amend::apply(&ctx, &made.proposal.id, &now()).unwrap();
    assert!(ctx.root.join("ops/dns.md").is_file());
    assert!(check(&ctx, today()).unwrap().ok());
}

#[test]
fn replacements_touch_only_the_requested_paths() {
    let (_dir, ctx) = scaffolded();
    let made = propose_edit(&ctx, "ORCHESTRATE.md", "Add a rule.", |t| {
        format!("{t}\nOne more rule.\n")
    });
    assert_eq!(made.proposal.files, vec!["ORCHESTRATE.md".to_string()]);
    let patch = std::fs::read_to_string(record_path(&ctx, &made.proposal.id, "patch")).unwrap();
    assert!(!patch.contains("deployment.md"));
}

#[test]
fn apply_is_refused_when_the_result_fails_check() {
    let (_dir, ctx) = scaffolded();
    let topic = read_context_file(&ctx, "ops/deployment.md").unwrap();
    let made = amend::propose_replacements(
        &ctx,
        &[("ops/orphan.md".to_string(), topic)],
        Some("Add an unrouted topic."),
        &now(),
    )
    .unwrap();
    assert!(!made.check.ok());
    assert!(
        made.proposal
            .flags()
            .iter()
            .any(|f| f.contains("fails check"))
    );
    match amend::apply(&ctx, &made.proposal.id, &now()).unwrap_err() {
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
fn apply_is_bound_to_the_reviewed_base() {
    let (_dir, ctx) = scaffolded();
    let made = propose_edit(
        &ctx,
        "ops/deployment.md",
        "Tagging rule.",
        add_after("## Releasing", "Tag from main."),
    );
    edit(&ctx.root, "ops/deployment.md", |t| {
        format!("{t}\nAn unrelated line far from the hunk.\n")
    });
    let err = amend::apply(&ctx, &made.proposal.id, &now()).unwrap_err();
    assert!(
        matches!(err, Error::Refused(ref m) if m.contains("has changed since")),
        "{err}"
    );
}

#[test]
fn a_failure_on_the_second_file_restores_the_first() {
    let (_dir, ctx) = scaffolded();
    let work = working_copy(&ctx);
    edit(work.path(), "ORCHESTRATE.md", |t| {
        format!("{t}\nFirst change.\n")
    });
    edit(
        work.path(),
        "ops/deployment.md",
        add_after("## Releasing", "Second change."),
    );
    let made = amend::propose_from_dir(&ctx, work.path(), Some("Two files."), &now()).unwrap();
    assert_eq!(made.proposal.files.len(), 2);
    let orchestrate = std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap();
    let deployment = std::fs::read_to_string(ctx.root.join("ops/deployment.md")).unwrap();
    let err = amend::apply_with_hook(&ctx, &made.proposal.id, &now(), &mut |point| {
        if matches!(point, Point::BeforeCommit { index: 1, .. }) {
            Err(std::io::Error::other("simulated disk failure"))
        } else {
            Ok(())
        }
    })
    .unwrap_err();
    assert!(
        matches!(err, Error::Refused(ref m) if m.contains("rolled back")),
        "{err}"
    );
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap(),
        orchestrate
    );
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ops/deployment.md")).unwrap(),
        deployment
    );
    assert_eq!(
        Store::new(&ctx).load(&made.proposal.id).unwrap().status,
        Status::Proposed
    );
    let staged: Vec<String> = std::fs::read_dir(ctx.root.join("ops"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(".crgp"))
        .collect();
    assert!(staged.is_empty(), "{staged:?}");
    amend::apply(&ctx, &made.proposal.id, &now()).unwrap();
}

#[test]
fn concurrent_apply_and_reject_resolve_to_one_outcome() {
    for _ in 0..5 {
        let (_dir, ctx) = scaffolded();
        let made = propose_edit(
            &ctx,
            "ops/deployment.md",
            "Race.",
            add_after("## Releasing", "Raced line."),
        );
        let ctx = Arc::new(ctx);
        let id = made.proposal.id.clone();
        let a = {
            let ctx = Arc::clone(&ctx);
            let id = id.clone();
            std::thread::spawn(move || amend::apply(&ctx, &id, &now()).is_ok())
        };
        let r = {
            let ctx = Arc::clone(&ctx);
            let id = id.clone();
            std::thread::spawn(move || amend::reject(&ctx, &id, &now()).is_ok())
        };
        let (applied, rejected) = (a.join().unwrap(), r.join().unwrap());
        assert!(applied ^ rejected, "applied {applied}, rejected {rejected}");
        let status = Store::new(&ctx).load(&id).unwrap().status;
        let changed = std::fs::read_to_string(ctx.root.join("ops/deployment.md"))
            .unwrap()
            .contains("Raced line.");
        if applied {
            assert_eq!(status, Status::Applied);
            assert!(changed);
        } else {
            assert_eq!(status, Status::Rejected);
            assert!(!changed);
        }
    }
}

#[test]
fn concurrent_proposals_get_distinct_complete_records() {
    for round in 0..50 {
        let (_dir, plain) = scaffolded();
        assert!(!plain.state_dir().exists(), "round {round}");
        let ctx = Arc::new(with_limits(&plain, |c| c.limits.max_waiting_proposals = 64));
        let threads = 32;
        let gate = Arc::new(std::sync::Barrier::new(threads));
        let handles: Vec<_> = (0..threads)
            .map(|n| {
                let ctx = Arc::clone(&ctx);
                let gate = Arc::clone(&gate);
                std::thread::spawn(move || {
                    let rel = format!("ops/archive/2026-01-{:02}-note.md", n + 1);
                    let body = format!(
                        "---\ntitle: \"Note {n}\"\nkind: \"archive\"\npurpose: \"Note {n}.\"\nlast_verified: \"2026-01-01\"\n---\n\nNote {n}.\n"
                    );
                    gate.wait();
                    amend::propose_replacements(&ctx, &[(rel, body)], Some(&format!("Note {n}.")), &now())
                        .map(|made| made.proposal)
                        .map_err(|e| format!("round {round}, thread {n}: {e}"))
                })
            })
            .collect();
        let proposals: Vec<_> = handles
            .into_iter()
            .map(|h| h.join().unwrap().unwrap())
            .collect();
        let mut ids: Vec<&str> = proposals.iter().map(|p| p.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), threads, "round {round}");
        for p in &proposals {
            let stored = Store::new(&ctx).load(&p.id).unwrap();
            assert_eq!(&stored, p);
            let patch = std::fs::read_to_string(record_path(&ctx, &p.id, "patch")).unwrap();
            assert!(patch.contains(&format!("+++ b/{}", p.files[0])), "{patch}");
        }
        let names: Vec<String> = std::fs::read_dir(ctx.state_dir().join("proposals"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.iter().all(|n| !n.starts_with(".stage")), "{names:?}");
    }
}

#[test]
fn a_symlinked_state_folder_is_refused() {
    let (dir, ctx) = scaffolded();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join(".crgp")).unwrap();
    let err = amend::propose_replacements(
        &ctx,
        &[("ORCHESTRATE.md".into(), "# Changed\n".into())],
        Some("x"),
        &now(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("symbolic link"), "{err}");
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);

    std::fs::remove_file(dir.path().join(".crgp")).unwrap();
    std::fs::create_dir(dir.path().join(".crgp")).unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join(".crgp/proposals")).unwrap();
    let err = amend::propose_replacements(
        &ctx,
        &[("ORCHESTRATE.md".into(), "# Changed\n".into())],
        Some("x"),
        &now(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("symbolic link"), "{err}");
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[test]
fn apply_never_writes_through_planted_symlinks() {
    let (dir, ctx) = scaffolded();
    let outside = tempfile::tempdir().unwrap();
    let victim = outside.path().join("victim.md");
    std::fs::write(&victim, "untouched").unwrap();
    let made = propose_edit(
        &ctx,
        "ops/deployment.md",
        "Line.",
        add_after("## Releasing", "Safe line."),
    );
    let planted = ["deployment.crgp-tmp", "deployment.md.tmp", ".crgp-stage-0"];
    for name in planted {
        std::os::unix::fs::symlink(&victim, dir.path().join("ops").join(name)).unwrap();
    }
    assert!(amend::apply(&ctx, &made.proposal.id, &now()).is_err());
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "untouched");
    for name in planted {
        std::fs::remove_file(dir.path().join("ops").join(name)).unwrap();
    }
    amend::apply(&ctx, &made.proposal.id, &now()).unwrap();
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "untouched");
    assert!(
        std::fs::read_to_string(dir.path().join("ops/deployment.md"))
            .unwrap()
            .contains("Safe line.")
    );

    let readme = read_context_file(&ctx, "ops/projects/README.md").unwrap();
    let made = amend::propose_replacements(
        &ctx,
        &[(
            "ops/projects/README.md".into(),
            format!("{readme}\nMore.\n"),
        )],
        Some("More."),
        &now(),
    )
    .unwrap();
    let projects = dir.path().join("ops/projects");
    std::fs::rename(&projects, outside.path().join("projects")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("projects"), &projects).unwrap();
    let before = std::fs::read_to_string(outside.path().join("projects/README.md")).unwrap();
    assert!(amend::apply(&ctx, &made.proposal.id, &now()).is_err());
    assert_eq!(
        std::fs::read_to_string(outside.path().join("projects/README.md")).unwrap(),
        before
    );
}

#[test]
fn case_variants_of_existing_files_are_refused() {
    let (_dir, ctx) = scaffolded();
    let topic = read_context_file(&ctx, "ops/deployment.md").unwrap();
    let err = amend::propose_replacements(
        &ctx,
        &[("ops/Deployment.md".into(), topic)],
        Some("Case."),
        &now(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("differs only in case"), "{err}");
}

#[test]
fn size_and_queue_limits_are_enforced() {
    let (_dir, ctx) = scaffolded();
    let small = with_limits(&ctx, |c| {
        c.limits.max_file_bytes = 4096;
    });
    let err = amend::propose_replacements(
        &small,
        &[("ORCHESTRATE.md".into(), "x".repeat(5000))],
        None,
        &now(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("byte file limit"), "{err}");
    let aggregate = with_limits(&ctx, |c| {
        c.limits.max_amendment_bytes = 150;
    });
    let err = amend::propose_replacements(
        &aggregate,
        &[
            ("ORCHESTRATE.md".into(), "x".repeat(100)),
            ("OPERATIONS.md".into(), "y".repeat(100)),
        ],
        None,
        &now(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("byte limit"), "{err}");
    let one = with_limits(&ctx, |c| {
        c.limits.max_waiting_proposals = 1;
    });
    propose_edit(&one, "ORCHESTRATE.md", "First.", |t| format!("{t}\nA.\n"));
    let err = amend::propose_replacements(
        &one,
        &[("OPERATIONS.md".into(), "# Index\n".into())],
        None,
        &now(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("already waiting"), "{err}");
}

fn backdate(ctx: &Context, id: &str, days: i64) {
    let store = Store::new(ctx);
    let mut p = store.load(id).unwrap();
    let old = now()
        .checked_sub(jiff::SignedDuration::from_hours(24 * days))
        .unwrap();
    p.date = amend::timestamp(&old);
    store.save(&p).unwrap();
}

#[test]
fn stalled_proposals_that_conflict_are_superseded() {
    let (_dir, ctx) = scaffolded();
    let store = Store::new(&ctx);
    let stale = propose_edit(
        &ctx,
        "ops/deployment.md",
        "First note.",
        add_after("## Releasing", "First note."),
    )
    .proposal;
    let recent = propose_edit(
        &ctx,
        "ops/deployment.md",
        "Second note.",
        add_after("## Releasing", "Second note."),
    )
    .proposal;
    backdate(&ctx, &stale.id, 4);
    assert!(amend::sweep(&ctx, &now()).unwrap().superseded.is_empty());

    edit(&ctx.root, "ops/deployment.md", |t| {
        t.replace("## Releasing", "## Shipping")
    });
    let sweep = amend::sweep(&ctx, &now()).unwrap();
    assert_eq!(sweep.superseded, vec![stale.id.clone()]);
    let p = store.load(&stale.id).unwrap();
    assert_eq!(p.status, Status::Superseded);
    assert!(p.decided.is_some());
    validate_against_schema(&serde_json::to_value(&p).unwrap());
    assert_eq!(store.load(&recent.id).unwrap().status, Status::Proposed);
}

#[test]
fn read_failures_never_supersede() {
    let (_dir, ctx) = scaffolded();
    let p = propose_edit(
        &ctx,
        "ops/deployment.md",
        "Note.",
        add_after("## Releasing", "Note."),
    )
    .proposal;
    backdate(&ctx, &p.id, 4);
    std::fs::remove_file(record_path(&ctx, &p.id, "bases.json")).unwrap();
    edit(&ctx.root, "ops/deployment.md", |t| {
        t.replace("## Releasing", "## Shipping")
    });
    let sweep = amend::sweep(&ctx, &now()).unwrap();
    assert!(sweep.superseded.is_empty());
    assert_eq!(sweep.skipped.len(), 1);
    assert_eq!(
        Store::new(&ctx).load(&p.id).unwrap().status,
        Status::Proposed
    );
}

#[test]
fn rejecting_records_the_decision() {
    let (_dir, ctx) = scaffolded();
    let made = propose_edit(&ctx, "ORCHESTRATE.md", "Add a rule.", |t| {
        format!("{t}\nOne more rule.\n")
    });
    let p = amend::reject(&ctx, &made.proposal.id, &now()).unwrap();
    assert_eq!(p.status, Status::Rejected);
    assert!(amend::apply(&ctx, &p.id, &now()).is_err());
    assert!(
        !std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md"))
            .unwrap()
            .contains("One more rule.")
    );
}

#[test]
fn proposals_without_changes_are_refused() {
    let (_dir, ctx) = scaffolded();
    let work = working_copy(&ctx);
    assert!(amend::propose_from_dir(&ctx, work.path(), None, &now()).is_err());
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
        let r = amend::propose_replacements(
            &ctx,
            &[(bad.to_string(), "x\n".to_string())],
            None,
            &now(),
        );
        assert!(r.is_err(), "{bad}");
    }
}

#[test]
fn reads_reject_traversal_and_symlinks() {
    let (dir, ctx) = scaffolded();
    assert!(read_context_file(&ctx, "ops/deployment.md").is_ok());
    assert!(read_context_file(&ctx, "OPERATIONS.md").is_ok());
    for bad in [
        "../x.md",
        "/etc/passwd",
        "ops/../../x.md",
        "~/x.md",
        "crgp.toml",
        "AGENTS.md",
        "ops/missing.md",
    ] {
        assert!(read_context_file(&ctx, bad).is_err(), "{bad}");
    }
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret.md"), "secret").unwrap();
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
    std::os::unix::fs::symlink(outside.path(), dir.path().join("ops/linked")).unwrap();
    assert!(read_context_file(&ctx, "ops/leak.md").is_err());
    assert!(read_context_file(&ctx, "ops/inside.md").is_err());
    assert!(read_context_file(&ctx, "ops/linked/secret.md").is_err());
}

fn two_file_proposal(ctx: &Context) -> (amend::Proposed, String, String) {
    let work = working_copy(ctx);
    edit(work.path(), "ORCHESTRATE.md", |t| {
        format!("{t}\nFirst change.\n")
    });
    edit(
        work.path(),
        "ops/deployment.md",
        add_after("## Releasing", "Second change."),
    );
    let made = amend::propose_from_dir(ctx, work.path(), Some("Two files."), &now()).unwrap();
    let a = std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap();
    let b = std::fs::read_to_string(ctx.root.join("ops/deployment.md")).unwrap();
    (made, a, b)
}

fn journal_dir(ctx: &Context) -> std::path::PathBuf {
    ctx.state_dir().join("journal")
}

fn journal_files(ctx: &Context) -> Vec<String> {
    std::fs::read_dir(journal_dir(ctx))
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_failed_sync_after_a_rename_is_still_rolled_back() {
    let (_dir, ctx) = scaffolded();
    let (made, a, b) = two_file_proposal(&ctx);
    let err = amend::apply_with_hook(&ctx, &made.proposal.id, &now(), &mut |point| {
        if matches!(point, Point::BeforeSync { index: 0, .. }) {
            Err(std::io::Error::other("simulated fsync failure"))
        } else {
            Ok(())
        }
    })
    .unwrap_err();
    assert!(
        matches!(err, Error::Refused(ref m) if m.contains("rolled back")),
        "{err}"
    );
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap(),
        a
    );
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ops/deployment.md")).unwrap(),
        b
    );
    assert!(journal_files(&ctx).is_empty());
    assert_eq!(
        Store::new(&ctx).load(&made.proposal.id).unwrap().status,
        Status::Proposed
    );
}

#[test]
fn a_failure_after_the_first_mutation_is_rolled_back() {
    let (_dir, ctx) = scaffolded();
    let (made, a, b) = two_file_proposal(&ctx);
    let err = amend::apply_with_hook(&ctx, &made.proposal.id, &now(), &mut |point| {
        if matches!(point, Point::BeforeSync { index: 1, .. }) {
            Err(std::io::Error::other("simulated failure"))
        } else {
            Ok(())
        }
    })
    .unwrap_err();
    assert!(
        matches!(err, Error::Refused(ref m) if m.contains("rolled back")),
        "{err}"
    );
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap(),
        a
    );
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ops/deployment.md")).unwrap(),
        b
    );
}

#[test]
fn an_archive_failure_after_commit_is_finished_by_the_next_command() {
    let (_dir, ctx) = scaffolded();
    let (made, _, _) = two_file_proposal(&ctx);
    let id = made.proposal.id.clone();
    let err = amend::apply_with_hook(&ctx, &id, &now(), &mut |point| {
        if point == Point::BeforeArchive {
            Err(std::io::Error::other("simulated archive failure"))
        } else {
            Ok(())
        }
    })
    .unwrap_err();
    assert!(err.to_string().contains("was applied"), "{err}");
    assert!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md"))
            .unwrap()
            .contains("First change.")
    );
    let journal = std::fs::read_to_string(journal_dir(&ctx).join(format!("{id}.json"))).unwrap();
    assert!(journal.contains("\"committed\""), "{journal}");
    assert!(!Store::new(&ctx).archive_dir().join(&id).exists());
    amend::sweep(&ctx, &now()).unwrap();
    assert!(journal_files(&ctx).is_empty());
    assert!(
        Store::new(&ctx)
            .archive_dir()
            .join(&id)
            .join(format!("{id}.json"))
            .is_file()
    );
    assert_eq!(Store::new(&ctx).load(&id).unwrap().status, Status::Applied);
}

fn identity_of(ctx: &Context) -> amend::Identity {
    serde_json::from_str(&std::fs::read_to_string(ctx.state_dir().join("context.json")).unwrap())
        .unwrap()
}

fn write_manual_journal(
    ctx: &Context,
    id: &str,
    changes: Vec<amend::JournalChange>,
    backup: Option<&str>,
) {
    let identity = identity_of(ctx);
    std::fs::create_dir_all(journal_dir(ctx)).unwrap();
    let journal = amend::Journal {
        proposal: id.to_string(),
        context: identity.id,
        root_dev: identity.root_dev,
        root_ino: identity.root_ino,
        phase: amend::Phase::Committing,
        backup: backup.map(str::to_string),
        changes,
    };
    std::fs::write(
        journal_dir(ctx).join(format!("{id}.json")),
        serde_json::to_string(&journal).unwrap(),
    )
    .unwrap();
}

fn change(path: &str, before: Option<&str>, after: Option<&str>) -> amend::JournalChange {
    amend::JournalChange {
        path: path.into(),
        existed_before: before.is_some(),
        exists_after: after.is_some(),
        base_sha256: before.map(amend::sha256),
        after_sha256: after.map(amend::sha256),
        staged: None,
        base_perms: None,
        restore_staged: None,
        base_label: None,
    }
}

#[test]
fn a_partial_apply_blocks_decisions_until_recovered() {
    let (_dir, ctx) = scaffolded();
    let made = propose_edit(&ctx, "ORCHESTRATE.md", "Rule.", |t| format!("{t}\nRule.\n"));
    let other = propose_edit(&ctx, "OPERATIONS.md", "Other.", |t| {
        format!("{t}\nOther.\n")
    });
    let id = made.proposal.id.clone();
    let original = std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap();
    let applied = format!("{original}\nRule.\n");
    let backup = ctx.state_dir().join("backups").join("manual");
    std::fs::create_dir_all(&backup).unwrap();
    std::fs::write(backup.join("ORCHESTRATE.md"), &original).unwrap();
    std::fs::write(ctx.root.join("ORCHESTRATE.md"), &applied).unwrap();
    write_manual_journal(
        &ctx,
        &id,
        vec![change("ORCHESTRATE.md", Some(&original), Some(&applied))],
        Some("manual"),
    );
    for result in [
        amend::reject(&ctx, &other.proposal.id, &now()).map(|_| ()),
        amend::sweep(&ctx, &now()).map(|_| ()),
        amend::apply(&ctx, &other.proposal.id, &now()).map(|_| ()),
    ] {
        let err = result.unwrap_err();
        assert!(err.to_string().contains("interrupted apply"), "{err}");
    }
    let done = amend::recover(&ctx, &now()).unwrap();
    assert_eq!(done.restored, vec![id.clone()]);
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap(),
        original
    );
    assert!(journal_files(&ctx).is_empty());
    amend::reject(&ctx, &other.proposal.id, &now()).unwrap();
}

#[test]
fn recovery_reports_unexpected_content_instead_of_overwriting_it() {
    let (_dir, ctx) = scaffolded();
    let made = propose_edit(&ctx, "ORCHESTRATE.md", "Rule.", |t| format!("{t}\nRule.\n"));
    let original = std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap();
    std::fs::write(ctx.root.join("ORCHESTRATE.md"), "# Edited by hand\n").unwrap();
    write_manual_journal(
        &ctx,
        &made.proposal.id,
        vec![change(
            "ORCHESTRATE.md",
            Some(&original),
            Some(&format!("{original}\nRule.\n")),
        )],
        None,
    );
    let done = amend::recover(&ctx, &now()).unwrap();
    assert!(done.restored.is_empty());
    assert_eq!(done.unresolved.len(), 1);
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap(),
        "# Edited by hand\n"
    );
    assert_eq!(journal_files(&ctx).len(), 1);
}

#[test]
fn a_crash_before_the_first_mutation_leaves_files_untouched() {
    use std::os::unix::fs::MetadataExt;
    let (_dir, ctx) = scaffolded();
    let (made, a, b) = two_file_proposal(&ctx);
    let before: Vec<_> = ["ORCHESTRATE.md", "ops/deployment.md"]
        .iter()
        .map(|r| {
            let m = std::fs::metadata(ctx.root.join(r)).unwrap();
            (m.ino(), m.mtime(), m.mtime_nsec())
        })
        .collect();
    let id = made.proposal.id.clone();
    let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = amend::apply_with_hook(&ctx, &id, &now(), &mut |point| {
            if matches!(point, Point::BeforeCommit { index: 0, .. }) {
                panic!("simulated crash");
            }
            Ok(())
        });
    }));
    assert!(crashed.is_err());
    let journal = std::fs::read_to_string(journal_dir(&ctx).join(format!("{id}.json"))).unwrap();
    assert!(journal.contains("\"committing\""), "{journal}");
    let done = amend::recover(&ctx, &now()).unwrap();
    assert_eq!(done.restored, vec![id.clone()]);
    let after: Vec<_> = ["ORCHESTRATE.md", "ops/deployment.md"]
        .iter()
        .map(|r| {
            let m = std::fs::metadata(ctx.root.join(r)).unwrap();
            (m.ino(), m.mtime(), m.mtime_nsec())
        })
        .collect();
    assert_eq!(before, after);
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap(),
        a
    );
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ops/deployment.md")).unwrap(),
        b
    );
    for dir in ["", "ops"] {
        let staged: Vec<String> = std::fs::read_dir(ctx.root.join(dir))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(".crgp-stage"))
            .collect();
        assert!(staged.is_empty(), "{staged:?}");
    }
    amend::apply(&ctx, &id, &now()).unwrap();
}

#[test]
fn recovery_syncs_the_folder_even_when_the_target_is_already_absent() {
    let (_dir, ctx) = scaffolded();
    let made = propose_edit(&ctx, "ORCHESTRATE.md", "Rule.", |t| format!("{t}\nRule.\n"));
    write_manual_journal(
        &ctx,
        &made.proposal.id,
        vec![change("ops/created.md", None, Some("new\n"))],
        None,
    );
    let mut synced = Vec::new();
    let err = amend::recover_with_hook(&ctx, &now(), &mut |point| {
        if let Point::RecoverSync { path } = point {
            synced.push(path.to_string());
            return Err(std::io::Error::other("simulated fsync failure"));
        }
        Ok(())
    })
    .unwrap_err();
    assert!(err.to_string().contains("simulated fsync failure"), "{err}");
    assert_eq!(synced, vec!["ops/created.md".to_string()]);
    assert_eq!(journal_files(&ctx).len(), 1);
    let done = amend::recover(&ctx, &now()).unwrap();
    assert_eq!(done.restored, vec![made.proposal.id.clone()]);
    assert!(journal_files(&ctx).is_empty());
}

#[test]
fn recovery_keeps_the_journal_when_a_parent_cannot_be_opened() {
    let is_root = std::process::Command::new("id")
        .arg("-u")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "0")
        .unwrap_or(false);
    if is_root {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let (_dir, ctx) = scaffolded();
    let made = propose_edit(&ctx, "ORCHESTRATE.md", "Rule.", |t| format!("{t}\nRule.\n"));
    std::fs::create_dir(ctx.root.join("ops/locked")).unwrap();
    std::fs::write(ctx.root.join("ops/locked/created.md"), "new\n").unwrap();
    write_manual_journal(
        &ctx,
        &made.proposal.id,
        vec![change("ops/locked/created.md", None, Some("new\n"))],
        None,
    );
    let locked = ctx.root.join("ops/locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let result = amend::recover(&ctx, &now());
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(result.is_err());
    assert_eq!(journal_files(&ctx).len(), 1);
    assert!(locked.join("created.md").exists());
    let done = amend::recover(&ctx, &now()).unwrap();
    assert_eq!(done.restored.len(), 1);
    assert!(!locked.join("created.md").exists());
}

#[test]
fn a_state_folder_is_bound_to_one_context() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let shared = tempfile::tempdir().unwrap();
    let state = shared.path().join("state");
    let open = |dir: &Path| {
        scaffold::init(dir, false, today()).unwrap();
        let mut config = Config::load(dir).unwrap();
        config.state = state.to_string_lossy().into_owned();
        Context::with_config(dir, config).unwrap()
    };
    let a = open(first.path());
    let b = open(second.path());
    let made = propose_edit(&a, "ORCHESTRATE.md", "Rule.", |t| format!("{t}\nRule.\n"));
    let id = made.proposal.id.clone();
    let refused = |r: Result<(), Error>| {
        let err = r.unwrap_err();
        assert!(err.to_string().contains("belongs to the context"), "{err}");
    };
    refused(
        amend::propose_replacements(
            &b,
            &[("ORCHESTRATE.md".into(), "# B\n".into())],
            None,
            &now(),
        )
        .map(|_| ()),
    );
    refused(amend::apply(&b, &id, &now()).map(|_| ()));
    refused(amend::reject(&b, &id, &now()).map(|_| ()));
    refused(amend::sweep(&b, &now()).map(|_| ()));
    refused(amend::recover(&b, &now()).map(|_| ()));
    assert!(
        !std::fs::read_to_string(second.path().join("ORCHESTRATE.md"))
            .unwrap()
            .contains("Rule.")
    );
    amend::apply(&a, &id, &now()).unwrap();
}

#[test]
fn a_proposal_whose_journal_would_be_unreadable_is_refused() {
    let (_dir, ctx) = scaffolded();
    let replacements: Vec<(String, String)> = (0..7000)
        .map(|n| (format!("ops/archive/2026-01-01-n{n}.md"), "x\n".to_string()))
        .collect();
    let roomy = with_limits(&ctx, |c| c.limits.max_files_per_proposal = 10_000);
    let err = amend::propose_replacements(&roomy, &replacements, Some("Many files."), &now())
        .unwrap_err();
    assert!(err.to_string().contains("journal of"), "{err}");
    assert!(Store::new(&ctx).list().unwrap().is_empty());
}

#[test]
fn a_proposal_with_too_many_files_is_refused_before_any_work() {
    let (_dir, ctx) = scaffolded();
    let replacements: Vec<(String, String)> = (0..100_000)
        .map(|n| (format!("ops/x{n}.md"), "x".to_string()))
        .collect();
    let started = std::time::Instant::now();
    let err = amend::propose_replacements(&ctx, &replacements, None, &now()).unwrap_err();
    assert!(err.to_string().contains("max_files_per_proposal"), "{err}");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
    assert!(!ctx.state_dir().join("proposals").exists());
}

#[test]
fn hidden_characters_in_frontmatter_and_paths_are_flagged_or_refused() {
    let (_dir, ctx) = scaffolded();
    let topic = read_context_file(&ctx, "ops/deployment.md").unwrap();
    let tags: String = "ignore this"
        .chars()
        .map(|c| char::from_u32(0xE0000 + c as u32).unwrap())
        .collect();
    for (title, body) in [
        ("Deployment\\u001b]0;PWNED\\u0007", String::new()),
        ("Deployment", tags.clone()),
        ("Deployment\\u200b", String::new()),
        ("Deployment\\u061c", String::new()),
        ("Deployment\\u2028", String::new()),
    ] {
        let content = topic
            .replace("title: \"Deployment\"", &format!("title: \"{title}\""))
            .replace(
                "## Rolling back",
                &format!("## Rolling back\n\nNote.{body}"),
            );
        let made = amend::propose_replacements(
            &ctx,
            &[("ops/deployment.md".into(), content)],
            Some("Flag check."),
            &now(),
        )
        .unwrap();
        let flags = made.proposal.flags().join("; ");
        assert!(flags.contains("invisible characters"), "{title}: {flags}");
        amend::reject(&ctx, &made.proposal.id, &now()).unwrap();
    }
    for path in ["ops/a\nb.md", "ops/a\u{e0041}.md", "ops/a\u{200b}.md"] {
        let err = amend::propose_replacements(&ctx, &[(path.into(), "x\n".into())], None, &now())
            .unwrap_err();
        assert!(
            err.to_string().contains("forbidden character"),
            "{path:?}: {err}"
        );
    }
}

#[test]
fn an_external_edit_before_commit_is_never_overwritten() {
    let (_dir, ctx) = scaffolded();
    let (made, a, _) = two_file_proposal(&ctx);
    let root = ctx.root.clone();
    let err = amend::apply_with_hook(&ctx, &made.proposal.id, &now(), &mut |point| {
        if matches!(point, Point::BeforeCommit { index: 1, .. }) {
            std::fs::write(root.join("ops/deployment.md"), "external edit\n")?;
        }
        Ok(())
    })
    .unwrap_err();
    assert!(
        err.to_string().contains("changed by another writer"),
        "{err}"
    );
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ops/deployment.md")).unwrap(),
        "external edit\n"
    );
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap(),
        a
    );
}

#[test]
fn an_external_create_before_commit_is_never_overwritten() {
    let (_dir, ctx) = scaffolded();
    let work = working_copy(&ctx);
    let topic = std::fs::read_to_string(ctx.root.join("ops/deployment.md"))
        .unwrap()
        .replace("Deployment", "DNS");
    edit(work.path(), "ops/dns.md", |_| topic);
    edit(work.path(), "OPERATIONS.md", |t| {
        t.replace(
            "| One project in depth |",
            "| Domains and DNS | ops/dns.md |\n| One project in depth |",
        )
    });
    let made = amend::propose_from_dir(&ctx, work.path(), None, &now()).unwrap();
    let index = std::fs::read_to_string(ctx.root.join("OPERATIONS.md")).unwrap();
    let root = ctx.root.clone();
    let err = amend::apply_with_hook(&ctx, &made.proposal.id, &now(), &mut |point| {
        if let Point::BeforeCommit {
            path: "ops/dns.md", ..
        } = point
        {
            std::fs::write(root.join("ops/dns.md"), "theirs\n")?;
        }
        Ok(())
    })
    .unwrap_err();
    assert!(
        err.to_string().contains("created by another writer"),
        "{err}"
    );
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ops/dns.md")).unwrap(),
        "theirs\n"
    );
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("OPERATIONS.md")).unwrap(),
        index
    );
}

#[test]
fn a_parent_moved_before_commit_is_detected() {
    let (_dir, ctx) = scaffolded();
    let made = propose_edit(&ctx, "ops/projects/README.md", "More.", |t| {
        format!("{t}\nMore.\n")
    });
    let root = ctx.root.clone();
    let err = amend::apply_with_hook(&ctx, &made.proposal.id, &now(), &mut |point| {
        if matches!(point, Point::BeforeCommit { .. }) {
            std::fs::rename(root.join("ops/projects"), root.join("ops/moved"))?;
            std::fs::create_dir(root.join("ops/projects"))?;
            std::fs::copy(
                root.join("ops/moved/README.md"),
                root.join("ops/projects/README.md"),
            )?;
        }
        Ok(())
    })
    .unwrap_err();
    assert!(err.to_string().contains("moved or replaced"), "{err}");
    for rel in ["ops/moved/README.md", "ops/projects/README.md"] {
        assert!(
            !std::fs::read_to_string(ctx.root.join(rel))
                .unwrap()
                .contains("More."),
            "{rel}"
        );
    }
}

#[test]
fn escaped_text_cannot_jam_the_queue() {
    let (_dir, ctx) = scaffolded();
    let summary = "\u{1}".repeat(300_000);
    let err = amend::propose_replacements(
        &ctx,
        &[("ORCHESTRATE.md".into(), "# Changed\n".into())],
        Some(&summary),
        &now(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("json file would be"), "{err}");
    let quotes = "\"".repeat(600_000);
    let err = amend::propose_replacements(
        &ctx,
        &[("ORCHESTRATE.md".into(), "# Changed\n".into())],
        Some(&quotes),
        &now(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("summary is"), "{err}");
    assert!(Store::new(&ctx).list().unwrap().is_empty());
    assert!(
        !ctx.state_dir().join("proposals").exists()
            || std::fs::read_dir(ctx.state_dir().join("proposals"))
                .unwrap()
                .count()
                == 0
    );
    propose_edit(&ctx, "ORCHESTRATE.md", "Still works.", |t| {
        format!("{t}\nOk.\n")
    });
}

#[test]
fn an_unreadable_live_base_never_supersedes() {
    let is_root = std::process::Command::new("id")
        .arg("-u")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "0")
        .unwrap_or(false);
    if is_root {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let (_dir, ctx) = scaffolded();
    let p = propose_edit(
        &ctx,
        "ops/deployment.md",
        "Note.",
        add_after("## Releasing", "Note."),
    )
    .proposal;
    backdate(&ctx, &p.id, 4);
    let file = ctx.root.join("ops/deployment.md");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
    let sweep = amend::sweep(&ctx, &now());
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let sweep = sweep.unwrap();
    assert!(sweep.superseded.is_empty());
    assert_eq!(sweep.skipped.len(), 1, "{:?}", sweep.skipped);
    assert_eq!(
        Store::new(&ctx).load(&p.id).unwrap().status,
        Status::Proposed
    );
}

#[test]
fn hard_linked_files_are_never_read_or_written() {
    let (dir, ctx) = scaffolded();
    let outside = tempfile::tempdir_in(dir.path().parent().unwrap()).unwrap();
    std::fs::write(outside.path().join("secret.md"), "secret").unwrap();
    if std::fs::hard_link(
        outside.path().join("secret.md"),
        dir.path().join("ops/linked.md"),
    )
    .is_err()
    {
        return;
    }
    let err = read_context_file(&ctx, "ops/linked.md").unwrap_err();
    assert!(err.to_string().contains("hard link"), "{err}");
    let report = check(&ctx, today()).unwrap();
    assert!(
        report
            .errors
            .iter()
            .any(|e| e.contains("ops/linked.md: has more than one hard link"))
    );
    let err = amend::propose_replacements(
        &ctx,
        &[("ops/linked.md".into(), "x\n".into())],
        None,
        &now(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("hard link"), "{err}");
    assert_eq!(
        std::fs::read_to_string(outside.path().join("secret.md")).unwrap(),
        "secret"
    );
}

fn running_as_root() -> bool {
    std::process::Command::new("id")
        .arg("-u")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "0")
        .unwrap_or(false)
}

fn with_state(ctx: &Context, state: &Path) -> Context {
    with_limits(ctx, |c| c.state = state.to_string_lossy().into_owned())
}

#[test]
fn a_symlinked_parent_above_the_state_folder_is_accepted() {
    let (_dir, ctx) = scaffolded();
    let elsewhere = tempfile::tempdir().unwrap();
    std::fs::create_dir(elsewhere.path().join("real")).unwrap();
    std::os::unix::fs::symlink(elsewhere.path().join("real"), elsewhere.path().join("link"))
        .unwrap();
    let above = with_state(&ctx, &elsewhere.path().join("link/state"));
    let made = propose_edit(&above, "ORCHESTRATE.md", "Rule.", |t| {
        format!("{t}\nRule.\n")
    });
    let id = made.proposal.id;
    assert!(
        elsewhere
            .path()
            .join("real/state/proposals")
            .join(&id)
            .join(format!("{id}.json"))
            .is_file()
    );
    amend::apply(&above, &id, &now()).unwrap();

    std::fs::create_dir(elsewhere.path().join("target")).unwrap();
    std::os::unix::fs::symlink(
        elsewhere.path().join("target"),
        elsewhere.path().join("real/at"),
    )
    .unwrap();
    let at = with_state(&ctx, &elsewhere.path().join("link/at"));
    let err = amend::propose_replacements(
        &at,
        &[("OPERATIONS.md".into(), "# I\n".into())],
        None,
        &now(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("symbolic link"), "{err}");
    assert_eq!(
        std::fs::read_dir(elsewhere.path().join("target"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn recovery_syncs_an_applied_record_before_clearing_the_journal() {
    let (_dir, ctx) = scaffolded();
    let made = propose_edit(&ctx, "ORCHESTRATE.md", "Rule.", |t| format!("{t}\nRule.\n"));
    let id = made.proposal.id.clone();
    let err = amend::apply_with_hook(&ctx, &id, &now(), &mut |point| {
        if matches!(point, Point::BeforeRecordSync { .. }) {
            return Err(std::io::Error::other("simulated fsync failure"));
        }
        Ok(())
    })
    .unwrap_err();
    assert!(err.to_string().contains("simulated fsync failure"), "{err}");
    assert_eq!(Store::new(&ctx).load(&id).unwrap().status, Status::Applied);
    assert_eq!(journal_files(&ctx).len(), 1);
    let mut synced = 0;
    let err = amend::recover_with_hook(&ctx, &now(), &mut |point| {
        if matches!(point, Point::BeforeRecordSync { .. }) {
            synced += 1;
            return Err(std::io::Error::other("simulated fsync failure"));
        }
        Ok(())
    })
    .unwrap_err();
    assert!(err.to_string().contains("simulated fsync failure"), "{err}");
    assert_eq!(synced, 1);
    assert_eq!(journal_files(&ctx).len(), 1);
    assert!(!Store::new(&ctx).archive_dir().join(&id).exists());
    let done = amend::recover(&ctx, &now()).unwrap();
    assert_eq!(done.finished_ids(), vec![id.clone()]);
    assert!(journal_files(&ctx).is_empty());
    assert!(
        Store::new(&ctx)
            .archive_dir()
            .join(&id)
            .join(format!("{id}.json"))
            .is_file()
    );
}

#[test]
fn an_interrupted_identity_publication_is_retried_cleanly() {
    let (_dir, ctx) = scaffolded();
    let root = crgp_core::snapshot::open_root(&ctx).unwrap();
    let state = amend::State::open_in(&ctx, &root, true).unwrap().unwrap();
    let err = amend::bind_with_hook(&ctx, &root, &state, &mut |point| {
        if point == Point::BeforeIdentityPublish {
            return Err(std::io::Error::other("simulated interruption"));
        }
        Ok(())
    })
    .unwrap_err();
    assert!(err.to_string().contains("simulated interruption"), "{err}");
    let names: Vec<String> = std::fs::read_dir(ctx.state_dir())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(!names.iter().any(|n| n == "context.json"), "{names:?}");
    assert!(
        !names.iter().any(|n| n.starts_with(".crgp-stage")),
        "{names:?}"
    );

    let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = amend::bind_with_hook(&ctx, &root, &state, &mut |point| {
            if point == Point::BeforeIdentityPublish {
                panic!("simulated crash");
            }
            Ok(())
        });
    }));
    assert!(crashed.is_err());
    assert!(!ctx.state_dir().join("context.json").exists());
    propose_edit(&ctx, "ORCHESTRATE.md", "Rule.", |t| format!("{t}\nRule.\n"));
    let identity: amend::Identity = serde_json::from_str(
        &std::fs::read_to_string(ctx.state_dir().join("context.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(identity.id.len(), 24);
}

#[test]
fn an_unreadable_identity_is_never_overwritten() {
    let (_dir, ctx) = scaffolded();
    std::fs::create_dir_all(ctx.state_dir()).unwrap();
    std::fs::write(ctx.state_dir().join("context.json"), "").unwrap();
    let err = amend::propose_replacements(
        &ctx,
        &[("ORCHESTRATE.md".into(), "# C\n".into())],
        None,
        &now(),
    )
    .unwrap_err();
    assert!(
        err.to_string().contains("safe to delete that file"),
        "{err}"
    );
    assert_eq!(
        std::fs::read_to_string(ctx.state_dir().join("context.json")).unwrap(),
        ""
    );

    std::fs::remove_file(ctx.state_dir().join("context.json")).unwrap();
    let made = propose_edit(&ctx, "ORCHESTRATE.md", "Rule.", |t| format!("{t}\nRule.\n"));
    std::fs::write(ctx.state_dir().join("context.json"), "{\"id\":").unwrap();
    let err = amend::reject(&ctx, &made.proposal.id, &now()).unwrap_err();
    assert!(err.to_string().contains("restore the file"), "{err}");
    assert_eq!(
        std::fs::read_to_string(ctx.state_dir().join("context.json")).unwrap(),
        "{\"id\":"
    );
}

#[test]
fn a_prepared_journal_whose_cleanup_fails_stays_retryable() {
    if running_as_root() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let (_dir, ctx) = scaffolded();
    let made = propose_edit(&ctx, "ORCHESTRATE.md", "Rule.", |t| format!("{t}\nRule.\n"));
    let id = made.proposal.id.clone();
    let locked = ctx.root.join("ops/locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::write(locked.join(".crgp-stage-abc"), "staged").unwrap();
    let identity = identity_of(&ctx);
    let journal = amend::Journal {
        proposal: id.clone(),
        context: identity.id,
        root_dev: identity.root_dev,
        root_ino: identity.root_ino,
        phase: amend::Phase::Prepared,
        backup: None,
        changes: vec![amend::JournalChange {
            path: "ops/locked/new.md".into(),
            existed_before: false,
            exists_after: true,
            base_sha256: None,
            after_sha256: Some(amend::sha256("new\n")),
            staged: Some(".crgp-stage-abc".into()),
            base_perms: None,
            restore_staged: None,
            base_label: None,
        }],
    };
    std::fs::create_dir_all(journal_dir(&ctx)).unwrap();
    std::fs::write(
        journal_dir(&ctx).join(format!("{id}.json")),
        serde_json::to_string(&journal).unwrap(),
    )
    .unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let recovered = amend::recover(&ctx, &now());
    let gated = amend::reject(&ctx, &id, &now());
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(recovered.is_err());
    assert!(gated.is_err());
    assert_eq!(journal_files(&ctx).len(), 1);
    assert!(locked.join(".crgp-stage-abc").exists());
    let done = amend::recover(&ctx, &now()).unwrap();
    assert_eq!(done.discarded, vec![id.clone()]);
    assert!(!locked.join(".crgp-stage-abc").exists());
    assert!(journal_files(&ctx).is_empty());
}

#[test]
fn an_in_context_state_path_never_follows_a_symlink() {
    let (dir, ctx) = scaffolded();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("cache")).unwrap();
    let mut absolute = ctx.config.clone();
    absolute.state = dir
        .path()
        .join("cache/state")
        .to_string_lossy()
        .into_owned();
    let err = Context::with_config(dir.path(), absolute).unwrap_err();
    assert!(
        err.to_string().contains("relative to the context root"),
        "{err}"
    );
    let state = "cache/state";
    let linked = with_limits(&ctx, |c| c.state = state.to_string());
    assert!(matches!(
        linked.state_location(),
        crgp_core::config::StateLocation::Inside(_)
    ));
    let err = amend::propose_replacements(
        &linked,
        &[("ORCHESTRATE.md".into(), "# Changed\n".into())],
        None,
        &now(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("symbolic link"), "{state}: {err}");
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[test]
fn operations_stay_on_the_root_that_was_opened() {
    let (dir, ctx) = scaffolded();
    let moved = dir.path().with_extension("moved");
    std::fs::rename(dir.path(), &moved).unwrap();
    std::fs::create_dir(dir.path()).unwrap();
    std::fs::write(dir.path().join("crgp.toml"), "index = \"OTHER.md\"\n").unwrap();
    assert_eq!(ctx.config.index, "OPERATIONS.md");
    let report = check(&ctx, today()).unwrap();
    assert!(report.ok(), "{:?}", report.errors);
    propose_edit(&ctx, "ORCHESTRATE.md", "Rule.", |t| format!("{t}\nRule.\n"));
    assert!(moved.join(".crgp/proposals").is_dir());
    assert!(!dir.path().join(".crgp").exists());
    std::fs::remove_dir_all(&moved).unwrap();
}

#[test]
fn init_refuses_a_symlinked_root() {
    let outside = tempfile::tempdir().unwrap();
    let place = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), place.path().join("ctx")).unwrap();
    assert!(scaffold::init(&place.path().join("ctx"), false, today()).is_err());
    assert!(scaffold::init(&place.path().join("ctx"), true, today()).is_err());
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[test]
fn init_refuses_a_symlinked_folder_inside_the_scaffold() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("ops")).unwrap();
    for force in [false, true] {
        let err = scaffold::init(dir.path(), force, today()).unwrap_err();
        assert!(err.to_string().contains("symbolic link"), "{err}");
    }
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
    assert!(!dir.path().join("OPERATIONS.md").exists());
}

#[test]
fn init_refuses_symlinked_and_hard_linked_destinations() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir_in(dir.path().parent().unwrap()).unwrap();
    let victim = outside.path().join("victim.md");
    std::fs::write(&victim, "keep").unwrap();
    std::os::unix::fs::symlink(&victim, dir.path().join("OPERATIONS.md")).unwrap();
    for force in [false, true] {
        let err = scaffold::init(dir.path(), force, today()).unwrap_err();
        assert!(err.to_string().contains("symbolic link"), "{err}");
    }
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
    std::fs::remove_file(dir.path().join("OPERATIONS.md")).unwrap();
    if std::fs::hard_link(&victim, dir.path().join("OPERATIONS.md")).is_ok() {
        let err = scaffold::init(dir.path(), true, today()).unwrap_err();
        assert!(err.to_string().contains("hard link"), "{err}");
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
    }
    assert!(!dir.path().join("ORCHESTRATE.md").exists());
}

#[test]
fn init_with_force_replaces_ordinary_files_atomically() {
    let dir = tempfile::tempdir().unwrap();
    scaffold::init(dir.path(), false, today()).unwrap();
    std::fs::write(dir.path().join("ORCHESTRATE.md"), "# Mine\n").unwrap();
    scaffold::init(dir.path(), true, today()).unwrap();
    assert!(
        std::fs::read_to_string(dir.path().join("ORCHESTRATE.md"))
            .unwrap()
            .starts_with("# Orchestration")
    );
}

#[test]
fn external_state_stays_on_the_handle_opened_with_the_context() {
    let place = tempfile::tempdir().unwrap();
    let root = place.path().join("ctx");
    let state = place.path().join("state");
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(&state).unwrap();
    scaffold::init(&root, false, today()).unwrap();
    std::fs::write(
        root.join("crgp.toml"),
        format!("state = \"{}\"\n", state.display()),
    )
    .unwrap();
    let ctx = Context::open(&root).unwrap();
    std::fs::rename(&root, place.path().join("ctx-moved")).unwrap();
    std::fs::rename(&state, place.path().join("state-moved")).unwrap();
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(&state).unwrap();
    let made = propose_edit(&ctx, "ORCHESTRATE.md", "Rule.", |t| format!("{t}\nRule.\n"));
    let id = made.proposal.id.clone();
    assert!(
        place
            .path()
            .join("state-moved/proposals")
            .join(&id)
            .is_dir()
    );
    assert_eq!(std::fs::read_dir(&state).unwrap().count(), 0);
    amend::apply(&ctx, &id, &now()).unwrap();
    assert!(
        std::fs::read_to_string(place.path().join("ctx-moved/ORCHESTRATE.md"))
            .unwrap()
            .contains("Rule.")
    );
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
}

#[test]
fn a_damaged_backup_is_never_restored() {
    let (_dir, ctx) = scaffolded();
    let made = propose_edit(&ctx, "ORCHESTRATE.md", "Rule.", |t| format!("{t}\nRule.\n"));
    let original = std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap();
    let applied = format!("{original}\nRule.\n");
    let backup = ctx.state_dir().join("backups").join("manual");
    std::fs::create_dir_all(&backup).unwrap();
    std::fs::write(backup.join("ORCHESTRATE.md"), "corrupted\n").unwrap();
    std::fs::write(ctx.root.join("ORCHESTRATE.md"), &applied).unwrap();
    write_manual_journal(
        &ctx,
        &made.proposal.id,
        vec![change("ORCHESTRATE.md", Some(&original), Some(&applied))],
        Some("manual"),
    );
    let done = amend::recover(&ctx, &now()).unwrap();
    assert!(done.restored.is_empty());
    assert_eq!(done.unresolved.len(), 1);
    assert!(
        done.unresolved[0].1[0].contains("backup"),
        "{:?}",
        done.unresolved
    );
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap(),
        applied
    );
    assert_eq!(journal_files(&ctx).len(), 1);
    std::fs::write(backup.join("ORCHESTRATE.md"), &original).unwrap();
    let done = amend::recover(&ctx, &now()).unwrap();
    assert_eq!(done.restored.len(), 1);
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap(),
        original
    );
}

#[test]
fn a_rejection_whose_archive_fails_is_finished_later() {
    let (_dir, ctx) = scaffolded();
    let made = propose_edit(&ctx, "ORCHESTRATE.md", "Rule.", |t| format!("{t}\nRule.\n"));
    let id = made.proposal.id.clone();
    let err = amend::reject_with_hook(&ctx, &id, &now(), &mut |point| {
        if point == Point::BeforeArchive {
            return Err(std::io::Error::other("simulated archive failure"));
        }
        Ok(())
    })
    .unwrap_err();
    assert!(err.to_string().contains("was rejected"), "{err}");
    assert_eq!(Store::new(&ctx).load(&id).unwrap().status, Status::Rejected);
    let journal = std::fs::read_to_string(journal_dir(&ctx).join(format!("{id}.json"))).unwrap();
    assert!(journal.contains("\"rejected\""), "{journal}");
    assert!(!Store::new(&ctx).archive_dir().join(&id).exists());
    let done = amend::recover(&ctx, &now()).unwrap();
    assert_eq!(done.finished_ids(), vec![id.clone()]);
    assert!(journal_files(&ctx).is_empty());
    assert!(
        Store::new(&ctx)
            .archive_dir()
            .join(&id)
            .join(format!("{id}.json"))
            .is_file()
    );
    assert_eq!(Store::new(&ctx).load(&id).unwrap().status, Status::Rejected);

    let other = propose_edit(&ctx, "OPERATIONS.md", "Other.", |t| {
        format!("{t}\nOther.\n")
    });
    let err = amend::reject_with_hook(&ctx, &other.proposal.id, &now(), &mut |point| {
        if matches!(point, Point::BeforeRecordSync { .. }) {
            return Err(std::io::Error::other("simulated fsync failure"));
        }
        Ok(())
    })
    .unwrap_err();
    assert!(err.to_string().contains("simulated fsync failure"), "{err}");
    amend::sweep(&ctx, &now()).unwrap();
    assert!(journal_files(&ctx).is_empty());
    assert_eq!(
        Store::new(&ctx).load(&other.proposal.id).unwrap().status,
        Status::Rejected
    );
}

#[test]
fn recovery_never_reads_an_oversized_live_file_whole() {
    let (_dir, ctx) = scaffolded();
    let made = propose_edit(&ctx, "ORCHESTRATE.md", "Rule.", |t| format!("{t}\nRule.\n"));
    let small = with_limits(&ctx, |c| c.limits.max_file_bytes = 4096);
    let original = std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap();
    let huge = "x".repeat(10_000);
    std::fs::write(ctx.root.join("ORCHESTRATE.md"), &huge).unwrap();
    write_manual_journal(
        &ctx,
        &made.proposal.id,
        vec![change(
            "ORCHESTRATE.md",
            Some(&original),
            Some(&format!("{original}\nRule.\n")),
        )],
        None,
    );
    let done = amend::recover(&small, &now()).unwrap();
    assert!(done.restored.is_empty());
    assert_eq!(done.unresolved.len(), 1);
    assert!(
        done.unresolved[0].1[0].contains("larger than"),
        "{:?}",
        done.unresolved
    );
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap(),
        huge
    );
    assert_eq!(journal_files(&ctx).len(), 1);
}

#[test]
fn apply_enforces_the_limits_in_force_when_it_runs() {
    let (dir, ctx) = scaffolded();
    let big = format!(
        "{}\n{}\n",
        read_context_file(&ctx, "ORCHESTRATE.md").unwrap(),
        "Long line. ".repeat(600)
    );
    let made = amend::propose_replacements(
        &ctx,
        &[("ORCHESTRATE.md".into(), big)],
        Some("Long."),
        &now(),
    )
    .unwrap();
    let before = std::fs::read_to_string(dir.path().join("ORCHESTRATE.md")).unwrap();
    std::fs::write(
        dir.path().join("crgp.toml"),
        "[limits]\nmax_file_bytes = 4096\n",
    )
    .unwrap();
    let lowered = Context::open(dir.path()).unwrap();
    assert_eq!(lowered.config.limits.max_file_bytes, 4096);
    let err = amend::apply(&lowered, &made.proposal.id, &now()).unwrap_err();
    assert!(err.to_string().contains("current limits"), "{err}");
    assert!(err.to_string().contains("byte file limit"), "{err}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("ORCHESTRATE.md")).unwrap(),
        before
    );
    assert!(journal_files(&lowered).is_empty());
    assert!(!lowered.state_dir().join("backups").exists());
    assert_eq!(
        Store::new(&lowered).load(&made.proposal.id).unwrap().status,
        Status::Proposed
    );
}

#[test]
fn opening_a_context_refuses_state_that_enters_and_leaves_it() {
    let (dir, _ctx) = scaffolded();
    let outside = tempfile::tempdir().unwrap();
    let aliases = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("cache/inner")).unwrap();
    std::os::unix::fs::symlink(dir.path().join("cache/inner"), aliases.path().join("alias"))
        .unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("cache/inner/back")).unwrap();
    let state = aliases.path().join("alias/back/state");
    std::fs::write(
        dir.path().join("crgp.toml"),
        format!("state = \"{}\"\n", state.display()),
    )
    .unwrap();
    let err = Context::open(dir.path()).unwrap_err();
    assert!(
        err.to_string().contains("relative to the context root"),
        "{err}"
    );
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
    assert!(!dir.path().join(".crgp").exists());
}

fn mode_of(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

#[test]
fn apply_rollback_and_recovery_keep_file_permissions() {
    use std::os::unix::fs::PermissionsExt;
    rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o022));
    let (_dir, ctx) = scaffolded();
    let file = ctx.root.join("ORCHESTRATE.md");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();

    let made = propose_edit(&ctx, "ORCHESTRATE.md", "One.", |t| format!("{t}\nOne.\n"));
    let applied = amend::apply(&ctx, &made.proposal.id, &now()).unwrap();
    assert_eq!(mode_of(&file), 0o600);
    assert_eq!(
        mode_of(&applied.backup.unwrap().join("ORCHESTRATE.md")),
        0o600
    );

    let made = propose_edit(&ctx, "ORCHESTRATE.md", "Two.", |t| format!("{t}\nTwo.\n"));
    let err = amend::apply_with_hook(&ctx, &made.proposal.id, &now(), &mut |point| {
        if matches!(point, Point::BeforeSync { .. }) {
            return Err(std::io::Error::other("simulated fsync failure"));
        }
        Ok(())
    })
    .unwrap_err();
    assert!(err.to_string().contains("rolled back"), "{err}");
    assert_eq!(mode_of(&file), 0o600);

    let id = made.proposal.id.clone();
    let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = amend::apply_with_hook(&ctx, &id, &now(), &mut |point| {
            if matches!(point, Point::BeforeSync { .. }) {
                panic!("simulated crash");
            }
            Ok(())
        });
    }));
    assert!(crashed.is_err());
    assert!(std::fs::read_to_string(&file).unwrap().contains("Two."));
    assert_eq!(mode_of(&file), 0o600);
    let done = amend::recover(&ctx, &now()).unwrap();
    assert_eq!(done.restored, vec![id]);
    assert!(!std::fs::read_to_string(&file).unwrap().contains("Two."));
    assert_eq!(mode_of(&file), 0o600);
}

#[test]
fn the_file_limit_applies_to_the_applied_result() {
    let (_dir, ctx) = scaffolded();
    let capped = with_limits(&ctx, |c| c.limits.max_files = 3);
    assert!(check(&capped, today()).unwrap().ok());

    let topic = std::fs::read_to_string(ctx.root.join("ops/deployment.md"))
        .unwrap()
        .replace("Deployment", "DNS");
    let index = std::fs::read_to_string(ctx.root.join("OPERATIONS.md"))
        .unwrap()
        .replace(
            "| One project in depth |",
            "| Domains and DNS | ops/dns.md |\n| One project in depth |",
        );
    let added = amend::propose_replacements(
        &capped,
        &[
            ("OPERATIONS.md".into(), index),
            ("ops/dns.md".into(), topic),
        ],
        Some("Add."),
        &now(),
    )
    .unwrap();
    assert!(!added.check.ok());
    let index = std::fs::read_to_string(ctx.root.join("OPERATIONS.md")).unwrap();
    let err = amend::apply(&capped, &added.proposal.id, &now()).unwrap_err();
    assert!(err.to_string().contains("over the limit of 3"), "{err}");
    assert!(!ctx.root.join("ops/dns.md").exists());
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("OPERATIONS.md")).unwrap(),
        index
    );
    assert!(journal_files(&capped).is_empty());
    amend::reject(&capped, &added.proposal.id, &now()).unwrap();

    let work = working_copy(&capped);
    std::fs::rename(
        work.path().join("ops/deployment.md"),
        work.path().join("ops/release.md"),
    )
    .unwrap();
    edit(work.path(), "OPERATIONS.md", |t| {
        t.replace(
            "ops/deployment.md](ops/deployment.md)",
            "ops/release.md](ops/release.md)",
        )
    });
    let swapped = amend::propose_from_dir(&capped, work.path(), Some("Rename."), &now()).unwrap();
    assert!(swapped.check.ok(), "{:?}", swapped.check.errors);
    amend::apply(&capped, &swapped.proposal.id, &now()).unwrap();
    assert!(ctx.root.join("ops/release.md").is_file());
    assert!(check(&capped, today()).unwrap().ok());
}

#[test]
fn an_interruption_while_staging_is_recoverable() {
    let (_dir, ctx) = scaffolded();
    let (made, a, b) = two_file_proposal(&ctx);
    let id = made.proposal.id.clone();
    let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = amend::apply_with_hook(&ctx, &id, &now(), &mut |point| {
            if point == (Point::AfterStage { index: 0 }) {
                panic!("simulated crash");
            }
            Ok(())
        });
    }));
    assert!(crashed.is_err());
    let journal = std::fs::read_to_string(journal_dir(&ctx).join(format!("{id}.json"))).unwrap();
    assert!(journal.contains("\"prepared\""), "{journal}");
    let staged = |dir: &str| -> Vec<String> {
        std::fs::read_dir(ctx.root.join(dir))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(".crgp-stage"))
            .collect()
    };
    assert_eq!(staged("").len() + staged("ops").len(), 1);
    let other = propose_edit(&ctx, "ops/projects/README.md", "Other.", |t| {
        format!("{t}\nOther.\n")
    });
    amend::reject(&ctx, &other.proposal.id, &now()).unwrap();
    assert!(staged("").is_empty() && staged("ops").is_empty());
    assert!(journal_files(&ctx).is_empty());
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap(),
        a
    );
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ops/deployment.md")).unwrap(),
        b
    );
    assert!(check(&ctx, today()).unwrap().ok());
    amend::apply(&ctx, &id, &now()).unwrap();
}

fn staged_files(ctx: &Context) -> Vec<String> {
    let mut out = Vec::new();
    for dir in ["", "ops", "ops/projects"] {
        if let Ok(entries) = std::fs::read_dir(ctx.root.join(dir)) {
            out.extend(
                entries
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .filter(|n| n.starts_with(".crgp-stage")),
            );
        }
    }
    out
}

#[test]
fn apply_refuses_files_with_extended_attributes_or_special_bits() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, ctx) = scaffolded();
    let file = ctx.root.join("ORCHESTRATE.md");
    let made = propose_edit(&ctx, "ORCHESTRATE.md", "Rule.", |t| format!("{t}\nRule.\n"));
    let handle = std::fs::File::open(&file).unwrap();
    let tagged = rustix::fs::fsetxattr(
        &handle,
        "user.crgp-test",
        b"1",
        rustix::fs::XattrFlags::empty(),
    )
    .is_ok();
    if tagged {
        let err = amend::apply(&ctx, &made.proposal.id, &now()).unwrap_err();
        assert!(err.to_string().contains("extended attributes"), "{err}");
        assert!(!ctx.state_dir().join("backups").exists());
        rustix::fs::fremovexattr(&handle, "user.crgp-test").unwrap();
    }
    for mode in [0o4644, 0o2644] {
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
        if mode_of(&file) & 0o7000 == 0 {
            continue;
        }
        let err = amend::apply(&ctx, &made.proposal.id, &now()).unwrap_err();
        assert!(
            err.to_string().contains("setuid, setgid or sticky"),
            "{err}"
        );
    }
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(journal_files(&ctx).is_empty());
    assert!(staged_files(&ctx).is_empty());
    amend::apply(&ctx, &made.proposal.id, &now()).unwrap();
}

#[test]
fn a_failed_ownership_change_refuses_the_apply_and_cleans_up() {
    let (_dir, ctx) = scaffolded();
    let made = propose_edit(&ctx, "ORCHESTRATE.md", "Rule.", |t| format!("{t}\nRule.\n"));
    let before = std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap();
    let err = amend::apply_with_hook(&ctx, &made.proposal.id, &now(), &mut |point| {
        if matches!(point, Point::BeforeOwnership { .. }) {
            return Err(std::io::Error::other("simulated fchown failure"));
        }
        Ok(())
    })
    .unwrap_err();
    assert!(
        err.to_string().contains("simulated fchown failure"),
        "{err}"
    );
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap(),
        before
    );
    assert!(staged_files(&ctx).is_empty());
    assert!(journal_files(&ctx).is_empty());
    assert_eq!(
        Store::new(&ctx).load(&made.proposal.id).unwrap().status,
        Status::Proposed
    );
}

#[test]
fn a_folder_with_a_default_acl_is_refused() {
    let (_dir, ctx) = scaffolded();
    let made = propose_edit(
        &ctx,
        "ops/deployment.md",
        "Line.",
        add_after("## Releasing", "Line."),
    );
    let mut acl = Vec::new();
    acl.extend_from_slice(&2u32.to_le_bytes());
    for (tag, perm) in [(0x01u16, 6u16), (0x04, 4), (0x20, 4)] {
        acl.extend_from_slice(&tag.to_le_bytes());
        acl.extend_from_slice(&perm.to_le_bytes());
        acl.extend_from_slice(&u32::MAX.to_le_bytes());
    }
    let ops = std::fs::File::open(ctx.root.join("ops")).unwrap();
    if rustix::fs::fsetxattr(
        &ops,
        "system.posix_acl_default",
        &acl,
        rustix::fs::XattrFlags::empty(),
    )
    .is_err()
    {
        return;
    }
    let err = amend::apply(&ctx, &made.proposal.id, &now()).unwrap_err();
    assert!(err.to_string().contains("access control list"), "{err}");
    assert!(journal_files(&ctx).is_empty());
    assert!(staged_files(&ctx).is_empty());
    rustix::fs::fremovexattr(&ops, "system.posix_acl_default").unwrap();
    amend::apply(&ctx, &made.proposal.id, &now()).unwrap();
}

#[test]
fn a_nested_orchestration_file_counts_once_in_both_counts() {
    let (dir, ctx) = scaffolded();
    let moved = std::fs::read_to_string(dir.path().join("ORCHESTRATE.md"))
        .unwrap()
        .replace("](OPERATIONS.md)", "](../OPERATIONS.md)");
    std::fs::write(dir.path().join("ops/conduct.md"), moved).unwrap();
    std::fs::remove_file(dir.path().join("ORCHESTRATE.md")).unwrap();
    let index = std::fs::read_to_string(dir.path().join("OPERATIONS.md"))
        .unwrap()
        .replace("](ORCHESTRATE.md)", "](ops/conduct.md)");
    std::fs::write(dir.path().join("OPERATIONS.md"), index).unwrap();
    let nested = with_limits(&ctx, |c| c.orchestration = "ops/conduct.md".into());
    let report = check(&nested, today()).unwrap();
    assert!(report.ok(), "{:?}", report.errors);
    assert_eq!(report.measures.files, 5);
    let conduct = std::fs::read_to_string(dir.path().join("ops/conduct.md")).unwrap();
    std::fs::remove_file(dir.path().join("ops/conduct.md")).unwrap();
    let capped = with_limits(&nested, |c| c.limits.max_files = 3);
    let made = amend::propose_replacements(
        &capped,
        &[("ops/conduct.md".into(), conduct.clone())],
        Some("Restore the conduct file."),
        &now(),
    )
    .unwrap();
    assert!(!made.check.ok());
    let err = amend::apply(&capped, &made.proposal.id, &now()).unwrap_err();
    assert!(err.to_string().contains("over the limit of 3"), "{err}");
    assert!(!dir.path().join("ops/conduct.md").exists());
    std::fs::write(dir.path().join("ops/conduct.md"), &conduct).unwrap();
    let live = check(&capped, today()).unwrap();
    assert!(
        live.errors.iter().any(|e| e.contains("more than 3 files")),
        "{:?}",
        live.errors
    );
    std::fs::remove_file(dir.path().join("ops/conduct.md")).unwrap();
    let roomy = with_limits(&nested, |c| c.limits.max_files = 4);
    amend::apply(&roomy, &made.proposal.id, &now()).unwrap();
    assert!(check(&roomy, today()).unwrap().ok());
}

#[test]
fn an_interruption_while_recovery_writes_is_recoverable() {
    let (_dir, ctx) = scaffolded();
    let (made, a, b) = two_file_proposal(&ctx);
    let id = made.proposal.id.clone();
    let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = amend::apply_with_hook(&ctx, &id, &now(), &mut |point| {
            if matches!(point, Point::BeforeSync { index: 1, .. }) {
                panic!("simulated crash");
            }
            Ok(())
        });
    }));
    assert!(crashed.is_err());
    let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = amend::recover_with_hook(&ctx, &now(), &mut |point| {
            if matches!(point, Point::RestoreStaged { .. }) {
                panic!("simulated crash during restore");
            }
            Ok(())
        });
    }));
    assert!(crashed.is_err());
    assert_eq!(staged_files(&ctx).len(), 1);
    let journal = std::fs::read_to_string(journal_dir(&ctx).join(format!("{id}.json"))).unwrap();
    assert!(journal.contains("restore_staged"), "{journal}");
    let done = amend::recover(&ctx, &now()).unwrap();
    assert_eq!(done.restored, vec![id.clone()]);
    assert!(staged_files(&ctx).is_empty(), "{:?}", staged_files(&ctx));
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap(),
        a
    );
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ops/deployment.md")).unwrap(),
        b
    );
    assert!(check(&ctx, today()).unwrap().ok());
}

#[cfg(target_os = "macos")]
#[test]
fn a_macos_acl_is_refused_before_any_write() {
    let (_dir, ctx) = scaffolded();
    let made = propose_edit(
        &ctx,
        "ops/deployment.md",
        "Line.",
        add_after("## Releasing", "Line."),
    );
    let target = ctx.root.join("ops/deployment.md");
    let before = std::fs::read_to_string(&target).unwrap();
    let status = std::process::Command::new("chmod")
        .arg("+a")
        .arg("everyone deny delete")
        .arg(&target)
        .status()
        .unwrap();
    assert!(status.success());
    let err = amend::apply(&ctx, &made.proposal.id, &now()).unwrap_err();
    assert!(err.to_string().contains("access control list"), "{err}");
    assert!(!err.to_string().contains("rolled back"), "{err}");
    assert!(!ctx.state_dir().join("backups").exists());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), before);
    assert!(journal_files(&ctx).is_empty());
    assert!(staged_files(&ctx).is_empty());
    let _ = std::process::Command::new("chmod")
        .arg("-N")
        .arg(&target)
        .status();
    let folder = ctx.root.join("ops");
    let status = std::process::Command::new("chmod")
        .arg("+a")
        .arg("everyone deny add_file,file_inherit")
        .arg(&folder)
        .status()
        .unwrap();
    assert!(status.success());
    let err = amend::apply(&ctx, &made.proposal.id, &now()).unwrap_err();
    let _ = std::process::Command::new("chmod")
        .arg("-N")
        .arg(&folder)
        .status();
    assert!(err.to_string().contains("access control list"), "{err}");
}

#[test]
fn an_apply_that_crosses_the_context_byte_budget_is_refused() {
    let (_dir, ctx) = scaffolded();
    for duplicate in ["OPERATIONS.md", "operations.md"] {
        let mut config = ctx.config.clone();
        config.orchestration = duplicate.into();
        let err = Context::with_config(&ctx.root, config).unwrap_err();
        assert!(err.to_string().contains("own file"), "{err}");
    }
    std::fs::hard_link(ctx.root.join("OPERATIONS.md"), ctx.root.join("ALIAS.md")).unwrap();
    let mut aliased = ctx.config.clone();
    aliased.orchestration = "ALIAS.md".into();
    let err = Context::with_config(&ctx.root, aliased).unwrap_err();
    assert!(err.to_string().contains("same file"), "{err}");
    std::fs::remove_file(ctx.root.join("ALIAS.md")).unwrap();
    let current = crgp_core::snapshot::Snapshot::take(&ctx)
        .unwrap()
        .byte_count;
    let capped = with_limits(&ctx, |c| c.limits.max_context_bytes = current + 50);
    assert!(check(&capped, today()).unwrap().ok());
    let made = amend::propose_replacements(
        &capped,
        &[(
            "ORCHESTRATE.md".into(),
            format!(
                "{}\n{}\n",
                read_context_file(&ctx, "ORCHESTRATE.md").unwrap(),
                "x".repeat(200)
            ),
        )],
        Some("Grow."),
        &now(),
    )
    .unwrap();
    assert!(!made.check.ok());
    let before = std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap();
    let err = amend::apply(&capped, &made.proposal.id, &now()).unwrap_err();
    assert!(err.to_string().contains("max_context_bytes"), "{err}");
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap(),
        before
    );
    assert!(journal_files(&capped).is_empty());
    assert!(check(&capped, today()).unwrap().ok());
    let small = amend::propose_replacements(
        &capped,
        &[(
            "ORCHESTRATE.md".into(),
            format!(
                "{}\nShort.\n",
                read_context_file(&ctx, "ORCHESTRATE.md").unwrap()
            ),
        )],
        Some("Small."),
        &now(),
    )
    .unwrap();
    amend::apply(&capped, &small.proposal.id, &now()).unwrap();
}

#[test]
fn a_permissions_change_after_staging_is_never_overwritten() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, ctx) = scaffolded();
    let file = ctx.root.join("ORCHESTRATE.md");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let made = propose_edit(&ctx, "ORCHESTRATE.md", "Rule.", |t| format!("{t}\nRule.\n"));
    let before = std::fs::read_to_string(&file).unwrap();
    let target = file.clone();
    let err = amend::apply_with_hook(&ctx, &made.proposal.id, &now(), &mut |point| {
        if matches!(point, Point::BeforeCommit { index: 0, .. }) {
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o600))?;
        }
        Ok(())
    })
    .unwrap_err();
    assert!(err.to_string().contains("mode, owner or group"), "{err}");
    assert_eq!(mode_of(&file), 0o600);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    assert!(journal_files(&ctx).is_empty());
    assert!(staged_files(&ctx).is_empty());
}

#[test]
fn a_failed_restore_cleanup_keeps_the_staging_name_for_a_retry() {
    if running_as_root() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let (_dir, ctx) = scaffolded();
    let (made, a, b) = two_file_proposal(&ctx);
    let id = made.proposal.id.clone();
    let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = amend::apply_with_hook(&ctx, &id, &now(), &mut |point| {
            if matches!(point, Point::BeforeSync { index: 1, .. }) {
                panic!("simulated crash");
            }
            Ok(())
        });
    }));
    assert!(crashed.is_err());
    let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = amend::recover_with_hook(&ctx, &now(), &mut |point| {
            if matches!(point, Point::RestoreStaged { .. }) {
                panic!("simulated crash during restore");
            }
            Ok(())
        });
    }));
    assert!(crashed.is_err());
    let orphans = staged_files(&ctx);
    assert_eq!(orphans.len(), 1);
    let journal_before =
        std::fs::read_to_string(journal_dir(&ctx).join(format!("{id}.json"))).unwrap();
    assert!(journal_before.contains(&orphans[0]));
    let root_mode = mode_of(&ctx.root);
    std::fs::set_permissions(&ctx.root, std::fs::Permissions::from_mode(0o555)).unwrap();
    let failed = amend::recover(&ctx, &now());
    std::fs::set_permissions(&ctx.root, std::fs::Permissions::from_mode(root_mode)).unwrap();
    assert!(failed.is_err(), "{failed:?}");
    let journal_after =
        std::fs::read_to_string(journal_dir(&ctx).join(format!("{id}.json"))).unwrap();
    assert!(journal_after.contains(&orphans[0]), "{journal_after}");
    let done = amend::recover(&ctx, &now()).unwrap();
    assert_eq!(done.restored, vec![id]);
    assert!(staged_files(&ctx).is_empty());
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap(),
        a
    );
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ops/deployment.md")).unwrap(),
        b
    );
}

fn stage_files_in(dir: &Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(".crgp-stage"))
        .map(|e| e.path())
        .collect()
}

#[test]
fn an_edit_to_a_committed_file_stops_the_inline_rollback() {
    let (_dir, ctx) = scaffolded();
    let (made, _, _) = two_file_proposal(&ctx);
    let root = ctx.root.clone();
    let err = amend::apply_with_hook(&ctx, &made.proposal.id, &now(), &mut |point| {
        if matches!(point, Point::BeforeSync { index: 1, .. }) {
            std::fs::write(root.join("ORCHESTRATE.md"), "edited by someone else\n")?;
            return Err(std::io::Error::other("simulated failure"));
        }
        Ok(())
    })
    .unwrap_err();
    assert!(err.to_string().contains("conflict"), "{err}");
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap(),
        "edited by someone else\n"
    );
    assert_eq!(journal_files(&ctx).len(), 1);
}

#[test]
fn an_edit_after_a_restore_is_staged_stops_recovery_for_that_file() {
    let (_dir, ctx) = scaffolded();
    let (made, _, _) = two_file_proposal(&ctx);
    let id = made.proposal.id.clone();
    let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = amend::apply_with_hook(&ctx, &id, &now(), &mut |point| {
            if matches!(point, Point::BeforeSync { index: 1, .. }) {
                panic!("simulated crash");
            }
            Ok(())
        });
    }));
    assert!(crashed.is_err());
    let root = ctx.root.clone();
    let done = amend::recover_with_hook(&ctx, &now(), &mut |point| {
        if let Point::RestoreStaged {
            path: "ORCHESTRATE.md",
        } = point
        {
            std::fs::write(root.join("ORCHESTRATE.md"), "edited during recovery\n")?;
        }
        Ok(())
    })
    .unwrap();
    assert!(done.restored.is_empty());
    assert_eq!(done.unresolved.len(), 1);
    assert!(
        done.unresolved[0]
            .1
            .iter()
            .any(|p| p.contains("changed during recovery")),
        "{:?}",
        done.unresolved
    );
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap(),
        "edited during recovery\n"
    );
    assert_eq!(journal_files(&ctx).len(), 1);
}

#[test]
fn a_staged_copy_changed_before_publication_is_never_published() {
    let (_dir, ctx) = scaffolded();
    let (made, a, b) = two_file_proposal(&ctx);
    let root = ctx.root.clone();
    let err = amend::apply_with_hook(&ctx, &made.proposal.id, &now(), &mut |point| {
        if point == (Point::AfterStage { index: 0 }) {
            for staged in stage_files_in(&root) {
                let mut text = std::fs::read_to_string(&staged)?;
                text.push_str("tampered\n");
                std::fs::write(&staged, text)?;
            }
        }
        Ok(())
    })
    .unwrap_err();
    assert!(
        err.to_string()
            .contains("staged copy of ORCHESTRATE.md changed"),
        "{err}"
    );
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap(),
        a
    );
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ops/deployment.md")).unwrap(),
        b
    );
    assert!(journal_files(&ctx).is_empty());
    assert!(staged_files(&ctx).is_empty());
}

#[test]
fn a_failed_forward_cleanup_keeps_the_journal_for_a_retry() {
    if running_as_root() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let (_dir, ctx) = scaffolded();
    let (made, a, _) = two_file_proposal(&ctx);
    let root = ctx.root.clone();
    let root_mode = mode_of(&root);
    let err = amend::apply_with_hook(&ctx, &made.proposal.id, &now(), &mut |point| {
        if point == (Point::AfterStage { index: 1 }) {
            std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o555))?;
            return Err(std::io::Error::other("simulated staging failure"));
        }
        Ok(())
    })
    .unwrap_err();
    std::fs::set_permissions(&ctx.root, std::fs::Permissions::from_mode(root_mode)).unwrap();
    assert!(err.to_string().contains("journal is kept"), "{err}");
    assert_eq!(journal_files(&ctx).len(), 1);
    assert!(!staged_files(&ctx).is_empty());
    let done = amend::recover(&ctx, &now()).unwrap();
    assert_eq!(done.discarded, vec![made.proposal.id.clone()]);
    assert!(staged_files(&ctx).is_empty());
    assert!(journal_files(&ctx).is_empty());
    assert_eq!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md")).unwrap(),
        a
    );
}

const LABEL: &str = "user.crgp-label";

fn read_label(path: &Path) -> Option<Vec<u8>> {
    let file = std::fs::File::open(path).ok()?;
    let mut buf = vec![0u8; 256];
    let n = rustix::fs::fgetxattr(&file, LABEL, &mut buf[..]).ok()?;
    buf.truncate(n);
    Some(buf)
}

fn set_label(path: &Path, value: &[u8]) -> bool {
    let file = std::fs::File::open(path).unwrap();
    rustix::fs::fsetxattr(&file, LABEL, value, rustix::fs::XattrFlags::empty()).is_ok()
}

#[test]
fn a_file_label_is_carried_through_apply_rollback_and_recovery() {
    let (_dir, plain) = scaffolded();
    let ctx = plain.with_label_attribute(LABEL);
    let file = ctx.root.join("ORCHESTRATE.md");
    let value = b"system_u:object_r:crgp_doc_t:s0";
    if !set_label(&file, value) {
        return;
    }
    let made = propose_edit(&ctx, "ORCHESTRATE.md", "One.", |t| format!("{t}\nOne.\n"));
    amend::apply(&ctx, &made.proposal.id, &now()).unwrap();
    assert_eq!(read_label(&file).as_deref(), Some(&value[..]));

    let made = propose_edit(&ctx, "ORCHESTRATE.md", "Two.", |t| format!("{t}\nTwo.\n"));
    let err = amend::apply_with_hook(&ctx, &made.proposal.id, &now(), &mut |point| {
        if matches!(point, Point::BeforeSync { .. }) {
            return Err(std::io::Error::other("simulated failure"));
        }
        Ok(())
    })
    .unwrap_err();
    assert!(err.to_string().contains("rolled back"), "{err}");
    assert_eq!(read_label(&file).as_deref(), Some(&value[..]));

    let id = made.proposal.id.clone();
    let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = amend::apply_with_hook(&ctx, &id, &now(), &mut |point| {
            if matches!(point, Point::BeforeSync { .. }) {
                panic!("simulated crash");
            }
            Ok(())
        });
    }));
    assert!(crashed.is_err());
    assert_eq!(read_label(&file).as_deref(), Some(&value[..]));
    let done = amend::recover(&ctx, &now()).unwrap();
    assert_eq!(done.restored, vec![id]);
    assert!(!std::fs::read_to_string(&file).unwrap().contains("Two."));
    assert_eq!(read_label(&file).as_deref(), Some(&value[..]));
}

#[test]
fn a_label_that_cannot_be_carried_refuses_the_apply() {
    let (_dir, plain) = scaffolded();
    let ctx = plain.with_label_attribute(LABEL);
    let file = ctx.root.join("ORCHESTRATE.md");
    if !set_label(&file, b"system_u:object_r:crgp_doc_t:s0") {
        return;
    }
    let made = propose_edit(&ctx, "ORCHESTRATE.md", "One.", |t| format!("{t}\nOne.\n"));
    let before = std::fs::read_to_string(&file).unwrap();
    let err = amend::apply_with_hook(&ctx, &made.proposal.id, &now(), &mut |point| {
        if matches!(point, Point::BeforeLabel { .. }) {
            return Err(std::io::Error::other("simulated label failure"));
        }
        Ok(())
    })
    .unwrap_err();
    assert!(err.to_string().contains("simulated label failure"), "{err}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    assert!(staged_files(&ctx).is_empty());
    assert!(journal_files(&ctx).is_empty());
}

fn crashed_after_both_commits(ctx: &Context) -> String {
    let (made, _, _) = two_file_proposal(ctx);
    let id = made.proposal.id.clone();
    let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = amend::apply_with_hook(ctx, &id, &now(), &mut |point| {
            if matches!(point, Point::BeforeSync { index: 1, .. }) {
                panic!("simulated crash");
            }
            Ok(())
        });
    }));
    assert!(crashed.is_err());
    id
}

#[test]
fn a_permissions_only_edit_during_recovery_is_a_conflict() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, ctx) = scaffolded();
    crashed_after_both_commits(&ctx);
    let root = ctx.root.clone();
    let done = amend::recover_with_hook(&ctx, &now(), &mut |point| {
        if let Point::RestoreStaged {
            path: "ORCHESTRATE.md",
        } = point
        {
            std::fs::set_permissions(
                root.join("ORCHESTRATE.md"),
                std::fs::Permissions::from_mode(0o600),
            )?;
        }
        Ok(())
    })
    .unwrap();
    assert!(done.restored.is_empty());
    assert!(
        done.unresolved[0]
            .1
            .iter()
            .any(|p| p.contains("ORCHESTRATE.md changed during recovery")),
        "{:?}",
        done.unresolved
    );
    assert_eq!(mode_of(&ctx.root.join("ORCHESTRATE.md")), 0o600);
    assert!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md"))
            .unwrap()
            .contains("First change.")
    );
    assert_eq!(journal_files(&ctx).len(), 1);
}

#[test]
fn a_replaced_restore_copy_during_recovery_is_a_conflict() {
    let (_dir, ctx) = scaffolded();
    crashed_after_both_commits(&ctx);
    let root = ctx.root.clone();
    let done = amend::recover_with_hook(&ctx, &now(), &mut |point| {
        if let Point::RestoreStaged {
            path: "ORCHESTRATE.md",
        } = point
        {
            for staged in stage_files_in(&root) {
                std::fs::remove_file(&staged)?;
                std::fs::write(&staged, "swapped in by someone else\n")?;
            }
        }
        Ok(())
    })
    .unwrap();
    assert!(done.restored.is_empty());
    assert!(!done.unresolved.is_empty());
    assert!(
        std::fs::read_to_string(ctx.root.join("ORCHESTRATE.md"))
            .unwrap()
            .contains("First change.")
    );
    assert_eq!(journal_files(&ctx).len(), 1);
}

#[test]
fn template_frontmatter_matches_the_frontmatter_schema() {
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../../../schema/frontmatter.schema.json")).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let mut checked = 0;
    for (rel, body) in scaffold::planned(today()) {
        if !body.starts_with("---\n") {
            continue;
        }
        let (fields, _) = crgp_core::frontmatter::parse(&body).unwrap();
        let object: serde_json::Map<String, serde_json::Value> = fields.into_iter().collect();
        let value = serde_json::Value::Object(object);
        let errors: Vec<String> = validator
            .iter_errors(&value)
            .map(|e| e.to_string())
            .collect();
        assert!(errors.is_empty(), "{rel}: {errors:?}");
        checked += 1;
    }
    assert_eq!(checked, 3);
    let bad = serde_json::json!({"title": "X", "kind": "archive", "purpose": "X.", "last_verified": "2026-01-01", "routes": ["x"]});
    assert!(!validator.is_valid(&bad));
}

#[test]
fn proposal_records_omit_covers_until_and_older_records_still_load() {
    let (_dir, ctx) = scaffolded();
    let made = propose_edit(&ctx, "ORCHESTRATE.md", "Rule.", |t| format!("{t}\nRule.\n"));
    let path = record_path(&ctx, &made.proposal.id, "json");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("covers_until"), "{text}");
    let mut old: serde_json::Value = serde_json::from_str(&text).unwrap();
    old["covers_until"] = serde_json::json!(0.0);
    validate_against_schema(&old);
    std::fs::write(&path, serde_json::to_string_pretty(&old).unwrap()).unwrap();
    let loaded = Store::new(&ctx).load(&made.proposal.id).unwrap();
    assert_eq!(loaded.covers_until, Some(0.0));
}

#[test]
fn a_variation_selector_payload_is_flagged_and_escaped() {
    let (_dir, ctx) = scaffolded();
    let payload: String = "secret instruction"
        .bytes()
        .map(|b| {
            if b >= 16 {
                char::from_u32(0xE0100 + b as u32 - 16).unwrap()
            } else {
                char::from_u32(0xFE00 + b as u32).unwrap()
            }
        })
        .collect();
    let made = propose_edit(&ctx, "ORCHESTRATE.md", "Hidden.", |t| {
        format!("{t}\nRelease on Tuesdays.{payload}\n")
    });
    assert!(
        made.proposal
            .flags()
            .iter()
            .any(|f| f.contains("invisible characters")),
        "{:?}",
        made.proposal.flags()
    );
    let escaped = crgp_core::text::escape_terminal(&payload);
    assert!(escaped.is_ascii(), "{escaped}");
    let emoji = propose_edit(&ctx, "OPERATIONS.md", "Emoji.", |t| {
        format!("{t}\nShip it \u{2705}\u{fe0f}\n")
    });
    assert!(
        emoji
            .proposal
            .flags()
            .iter()
            .any(|f| f.contains("invisible characters"))
    );
}
