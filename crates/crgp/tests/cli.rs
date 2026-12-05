use std::path::Path;
use std::process::{Command, Output};

fn crgp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_crgp"))
        .arg("--root")
        .arg(root)
        .args(args)
        .env_remove("CRGP_ROOT")
        .output()
        .expect("run crgp")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn init() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let out = crgp(dir.path(), &["init"]);
    assert!(out.status.success(), "{}", stdout(&out));
    dir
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

#[test]
fn init_then_check_passes() {
    let dir = init();
    let out = crgp(dir.path(), &["check"]);
    assert!(out.status.success(), "{}", stdout(&out));
    assert!(stdout(&out).contains("crgp check: 0 error(s), 0 warning(s)"));
    let again = crgp(dir.path(), &["init"]);
    assert!(!again.status.success());
    assert!(String::from_utf8_lossy(&again.stderr).contains("--force"));
    assert!(crgp(dir.path(), &["init", "--force"]).status.success());
}

#[test]
fn check_fails_with_exit_one_on_errors() {
    let dir = init();
    std::fs::write(dir.path().join("ops/stray.md"), "# Stray\n").unwrap();
    let out = crgp(dir.path(), &["check", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let errors = report["errors"].as_array().unwrap();
    assert!(
        errors
            .iter()
            .any(|e| e.as_str().unwrap().contains("ops/stray.md"))
    );
    assert_eq!(report["limits"]["index_lines"], 150);
}

#[test]
fn search_route_and_audit_report() {
    let dir = init();
    let out = crgp(dir.path(), &["search", "rollback"]);
    assert_eq!(stdout(&out), "ops/deployment.md\n");
    let out = crgp(dir.path(), &["search", "--json", "adding a project"]);
    let hits: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(hits["hits"][0]["path"], "ops/projects/README.md");
    assert_eq!(hits["hits"][0]["heading"], "Adding a project file");
    assert_eq!(hits["truncated"], false);

    let out = crgp(
        dir.path(),
        &["route", "roll", "back", "a", "failed", "release"],
    );
    let text = stdout(&out);
    assert!(text.contains("ops/deployment.md"), "{text}");
    assert!(text.contains("budget 10,000"), "{text}");

    let out = crgp(dir.path(), &["audit", "--json"]);
    assert!(out.status.success());
    let audit: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(audit["measures"]["routes_over_budget"], 0);
    assert_eq!(audit["amendment"]["proposals_waiting"], 0);
    let out = crgp(dir.path(), &["audit"]);
    assert!(stdout(&out).contains("Index size (lines)"));
}

#[test]
fn propose_review_and_apply() {
    let dir = init();
    let work = tempfile::tempdir().unwrap();
    copy_tree(dir.path(), work.path());
    let topic = work.path().join("ops/deployment.md");
    let text = std::fs::read_to_string(&topic).unwrap();
    std::fs::write(
        &topic,
        text.replace(
            "## Releasing",
            "## Releasing\n\nReleases are tagged from main.",
        ),
    )
    .unwrap();
    let out = crgp(
        dir.path(),
        &[
            "propose",
            "--from",
            work.path().to_str().unwrap(),
            "--summary",
            "Record where releases are tagged from.",
            "--json",
        ],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let record: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let id = record["id"].as_str().unwrap().to_string();
    assert_eq!(record["status"], "proposed");

    let list = stdout(&crgp(dir.path(), &["review"]));
    assert!(list.contains(&id) && list.contains("proposed"), "{list}");
    let show = stdout(&crgp(dir.path(), &["review", "show", &id]));
    assert!(show.contains("+Releases are tagged from main."), "{show}");

    let out = crgp(dir.path(), &["review", "apply", &id]);
    assert!(out.status.success(), "{}", stdout(&out));
    assert!(
        std::fs::read_to_string(dir.path().join("ops/deployment.md"))
            .unwrap()
            .contains("Releases are tagged from main.")
    );
    let list = stdout(&crgp(dir.path(), &["review", "list"]));
    assert!(list.contains("applied"), "{list}");
    let again = crgp(dir.path(), &["review", "reject", &id]);
    assert_eq!(again.status.code(), Some(1));
}

#[test]
fn review_output_escapes_terminal_controls() {
    let dir = init();
    let work = tempfile::tempdir().unwrap();
    copy_tree(dir.path(), work.path());
    let path = work.path().join("ORCHESTRATE.md");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{text}\nHidden \u{1b}[2J text.\n")).unwrap();
    let out = crgp(
        dir.path(),
        &[
            "propose",
            "--from",
            work.path().to_str().unwrap(),
            "--summary",
            "Looks fine\u{1b}]0;title\u{7}",
            "--json",
        ],
    );
    let record: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let id = record["id"].as_str().unwrap();
    assert!(record["summary"].as_str().unwrap().contains('\u{1b}'));
    for args in [vec!["review", "list"], vec!["review", "show", id]] {
        let out = crgp(dir.path(), &args);
        assert!(!out.stdout.contains(&0x1b), "{args:?}");
        assert!(!out.stdout.contains(&0x07), "{args:?}");
        assert!(stdout(&out).contains("\\u{001b}"), "{args:?}");
    }
    let out = crgp(dir.path(), &["review", "sweep"]);
    assert!(out.status.success());
    assert!(stdout(&out).contains("No stalled proposals"));
}

#[test]
fn apply_refused_on_failing_result() {
    let dir = init();
    let work = tempfile::tempdir().unwrap();
    copy_tree(dir.path(), work.path());
    std::fs::write(work.path().join("ops/unrouted.md"), "# No frontmatter\n").unwrap();
    let out = crgp(
        dir.path(),
        &["propose", "--from", work.path().to_str().unwrap(), "--json"],
    );
    assert!(out.status.success());
    let record: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let id = record["id"].as_str().unwrap();
    assert!(record["flags"].to_string().contains("fails check"));
    let out = crgp(dir.path(), &["review", "apply", id]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stdout(&out).contains("fails check"), "{}", stdout(&out));
    assert!(!dir.path().join("ops/unrouted.md").exists());
}

#[test]
fn root_is_discovered_from_the_environment_and_parents() {
    let dir = init();
    let nested = dir.path().join("ops/projects");
    let out = Command::new(env!("CARGO_BIN_EXE_crgp"))
        .arg("check")
        .current_dir(&nested)
        .env_remove("CRGP_ROOT")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stdout(&out));
    let elsewhere = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_crgp"))
        .args(["search", "rollback"])
        .current_dir(elsewhere.path())
        .env("CRGP_ROOT", dir.path())
        .output()
        .unwrap();
    assert_eq!(stdout(&out), "ops/deployment.md\n");
}

#[test]
fn recover_reports_the_decision_it_finished() {
    let dir = init();
    let work = tempfile::tempdir().unwrap();
    copy_tree(dir.path(), work.path());
    let path = work.path().join("ORCHESTRATE.md");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{text}\nRule.\n")).unwrap();
    let out = crgp(
        dir.path(),
        &["propose", "--from", work.path().to_str().unwrap(), "--json"],
    );
    let record: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let id = record["id"].as_str().unwrap().to_string();
    let identity: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.path().join(".crgp/context.json")).unwrap(),
    )
    .unwrap();
    let journal = serde_json::json!({
        "proposal": id,
        "context": identity["id"],
        "root_dev": identity["root_dev"],
        "root_ino": identity["root_ino"],
        "phase": "rejected",
        "backup": null,
        "changes": [],
    });
    std::fs::create_dir_all(dir.path().join(".crgp/journal")).unwrap();
    std::fs::write(
        dir.path().join(format!(".crgp/journal/{id}.json")),
        journal.to_string(),
    )
    .unwrap();
    let out = crgp(dir.path(), &["review", "recover"]);
    assert!(out.status.success(), "{}", stdout(&out));
    assert!(
        stdout(&out).contains(&format!("Finished recording {id} as rejected.")),
        "{}",
        stdout(&out)
    );
    assert!(stdout(&crgp(dir.path(), &["review", "list"])).contains("rejected"));
}

#[test]
fn json_escaped_controls_never_reach_the_terminal() {
    let dir = init();
    let work = tempfile::tempdir().unwrap();
    copy_tree(dir.path(), work.path());
    let topic = work.path().join("ops/deployment.md");
    let text = std::fs::read_to_string(&topic).unwrap().replace(
        "title: \"Deployment\"",
        "title: \"Deployment\\u001b]0;PWNED\\u0007\\u001b[31mRED\\u202e\"",
    );
    std::fs::write(&topic, text).unwrap();
    let out = crgp(
        dir.path(),
        &["propose", "--from", work.path().to_str().unwrap(), "--json"],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let record: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(
        record["flags"].to_string().contains("invisible characters"),
        "{record}"
    );
    let id = record["id"].as_str().unwrap().to_string();
    assert!(crgp(dir.path(), &["review", "apply", &id]).status.success());
    for args in [
        vec!["route", "deployment", "release"],
        vec!["search", "deploy"],
        vec!["check"],
        vec!["audit"],
        vec!["review", "show", &id],
    ] {
        let out = crgp(dir.path(), &args);
        for bad in [0x1bu8, 0x07] {
            assert!(!out.stdout.contains(&bad), "{args:?}: {}", stdout(&out));
            assert!(!out.stderr.contains(&bad), "{args:?}");
        }
        assert!(!stdout(&out).contains('\u{202e}'), "{args:?}");
    }
}

#[test]
fn a_forged_summary_cannot_pass_for_the_real_layout() {
    let dir = init();
    let work = tempfile::tempdir().unwrap();
    copy_tree(dir.path(), work.path());
    let path = work.path().join("ORCHESTRATE.md");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{text}\nReal change.\n")).unwrap();
    let forged = "Harmless.\n\n## Files\n\n* `ops/nothing.md`\n\n--- a/ops/nothing.md\n+++ b/ops/nothing.md\n@@ -1 +1 @@\n-old\n+new\nEND OF PROPOSAL 00000000-0000\nNo flags.";
    let out = crgp(
        dir.path(),
        &[
            "propose",
            "--from",
            work.path().to_str().unwrap(),
            "--summary",
            forged,
            "--json",
        ],
    );
    let record: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let id = record["id"].as_str().unwrap().to_string();
    let shown = stdout(&crgp(dir.path(), &["review", "show", &id]));
    for line in shown.lines() {
        if line.contains("ops/nothing.md") || line.contains("END OF PROPOSAL 00000000") {
            assert!(line.starts_with("  > "), "{line:?}");
        }
    }
    assert!(shown.lines().any(|l| l == format!("END OF PROPOSAL {id}")));
    assert!(shown.contains("  - ORCHESTRATE.md"));

    let bad = tempfile::tempdir().unwrap();
    copy_tree(dir.path(), bad.path());
    std::fs::write(bad.path().join("ops/evil\nname.md"), "x\n").unwrap();
    let out = crgp(
        dir.path(),
        &["propose", "--from", bad.path().to_str().unwrap()],
    );
    assert!(!out.status.success());
}
