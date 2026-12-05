use rmcp::ServiceExt;
use rmcp::model::{CallToolRequestParams, ReadResourceRequestParams};
use rmcp::transport::{ConfigureCommandExt, TokioChildProcess};
use serde_json::{Value, json};

fn init() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_crgp"))
        .arg("init")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(out.status.success());
    dir
}

fn args(value: Value) -> serde_json::Map<String, Value> {
    value.as_object().unwrap().clone()
}

fn text_of(result: &rmcp::model::CallToolResult) -> String {
    result
        .content
        .iter()
        .filter_map(|c| c.as_text().map(|t| t.text.clone()))
        .collect::<Vec<_>>()
        .join("")
}

#[tokio::test]
async fn serve_exposes_read_and_propose_but_never_apply() {
    let dir = init();
    let root = dir.path().to_path_buf();
    let outside = tempfile::tempdir().unwrap();
    let leak = "---\ntitle: \"Leaked secret topic\"\nkind: \"topic\"\npurpose: \"Leaked.\"\nroutes: [\"leaked\"]\nlast_verified: \"2026-12-01\"\n---\n\n# Leaked\n";
    std::fs::write(outside.path().join("leak.md"), leak).unwrap();
    std::os::unix::fs::symlink(outside.path().join("leak.md"), root.join("ops/leak.md")).unwrap();
    std::os::unix::fs::symlink(outside.path(), root.join("ops/linked")).unwrap();
    std::fs::write(outside.path().join("hard.md"), leak).unwrap();
    let hard_linked =
        std::fs::hard_link(outside.path().join("hard.md"), root.join("ops/hard.md")).is_ok();
    let transport = TokioChildProcess::new(
        tokio::process::Command::new(env!("CARGO_BIN_EXE_crgp")).configure(|cmd| {
            cmd.arg("--root")
                .arg(&root)
                .arg("serve")
                .env_remove("CRGP_ROOT");
        }),
    )
    .unwrap();
    let client = ().serve(transport).await.unwrap();

    let tools = client.list_all_tools().await.unwrap();
    let mut names: Vec<String> = tools.iter().map(|t| t.name.to_string()).collect();
    names.sort();
    assert_eq!(
        names,
        vec![
            "audit",
            "check",
            "list_proposals",
            "propose_amendment",
            "read_file",
            "route",
            "search"
        ]
    );
    for tool in &tools {
        let name = tool.name.to_lowercase();
        assert!(
            !["apply", "reject", "approve", "decide"]
                .iter()
                .any(|w| name.contains(w)),
            "{name}"
        );
    }

    let found = client
        .call_tool(
            CallToolRequestParams::new("search").with_arguments(args(json!({"text": "rollback"}))),
        )
        .await
        .unwrap();
    let hits: Value = serde_json::from_str(&text_of(&found)).unwrap();
    assert_eq!(hits["hits"][0]["path"], "ops/deployment.md");

    let escape = client
        .call_tool(
            CallToolRequestParams::new("read_file")
                .with_arguments(args(json!({"path": "../etc/passwd"}))),
        )
        .await
        .unwrap();
    assert_eq!(escape.is_error, Some(true));
    let absolute = client
        .call_tool(
            CallToolRequestParams::new("read_file")
                .with_arguments(args(json!({"path": "/etc/passwd"}))),
        )
        .await
        .unwrap();
    assert_eq!(absolute.is_error, Some(true));
    let ok = client
        .call_tool(
            CallToolRequestParams::new("read_file")
                .with_arguments(args(json!({"path": "ops/deployment.md"}))),
        )
        .await
        .unwrap();
    assert!(text_of(&ok).contains("# Deployment"));

    for (tool, arguments) in [
        ("search", json!({"text": "leaked"})),
        (
            "search",
            json!({"text": "leaked", "archive": true, "projects": true, "topics": true}),
        ),
        ("route", json!({"task": "leaked secret topic"})),
    ] {
        let out = client
            .call_tool(CallToolRequestParams::new(tool).with_arguments(args(arguments)))
            .await
            .unwrap();
        let body: Value = serde_json::from_str(&text_of(&out)).unwrap();
        let paths: Vec<String> = match tool {
            "route" => body["matches"].as_array().unwrap().clone(),
            _ => body["hits"].as_array().unwrap().clone(),
        }
        .iter()
        .map(|m| m["path"].as_str().unwrap().to_string())
        .collect();
        assert!(
            paths
                .iter()
                .all(|p| !p.contains("leak") && !p.contains("linked")),
            "{tool}: {body}"
        );
        assert!(!body.to_string().contains("Leaked"), "{tool}: {body}");
    }
    let mut refused = vec!["ops/leak.md", "ops/linked/leak.md"];
    if hard_linked {
        refused.push("ops/hard.md");
    }
    for path in refused {
        let out = client
            .call_tool(
                CallToolRequestParams::new("read_file").with_arguments(args(json!({"path": path}))),
            )
            .await
            .unwrap();
        assert_eq!(out.is_error, Some(true), "{path}");
        assert!(!text_of(&out).contains("Leaked"));
    }
    let checked = client
        .call_tool(CallToolRequestParams::new("check").with_arguments(args(json!({}))))
        .await
        .unwrap();
    assert!(text_of(&checked).contains("ops/leak.md: is a symbolic link"));
    assert!(!text_of(&checked).contains("Leaked secret topic"));

    let original = std::fs::read_to_string(root.join("ops/deployment.md")).unwrap();
    let changed = original.replace(
        "## Releasing",
        "## Releasing\n\nReleases are tagged from main.",
    );
    let proposed = client
        .call_tool(
            CallToolRequestParams::new("propose_amendment").with_arguments(args(json!({
                "files": [{"path": "ops/deployment.md", "content": changed}],
                "summary": "Record where releases are tagged from."
            }))),
        )
        .await
        .unwrap();
    assert_ne!(proposed.is_error, Some(true), "{}", text_of(&proposed));
    let body: Value = serde_json::from_str(&text_of(&proposed)).unwrap();
    assert_eq!(body["proposal"]["status"], "proposed");
    let id = body["proposal"]["id"].as_str().unwrap().to_string();
    assert_eq!(
        std::fs::read_to_string(root.join("ops/deployment.md")).unwrap(),
        original
    );
    assert!(
        root.join(format!(".crgp/proposals/{id}/{id}.patch"))
            .is_file()
    );

    let listed = client
        .call_tool(CallToolRequestParams::new("list_proposals").with_arguments(args(json!({}))))
        .await
        .unwrap();
    let listed: Value = serde_json::from_str(&text_of(&listed)).unwrap();
    assert_eq!(listed["proposals"][0]["id"], id.as_str());
    assert_eq!(listed["proposals"][0]["status"], "proposed");
    assert!(listed["proposals"][0].get("host").is_none());
    assert!(body["proposal"].get("host").is_none());
    let root_text = root.display().to_string();
    let missing = client
        .call_tool(
            CallToolRequestParams::new("read_file")
                .with_arguments(args(json!({"path": "ops/missing.md"}))),
        )
        .await
        .unwrap();
    assert!(
        !text_of(&missing).contains(&root_text),
        "{}",
        text_of(&missing)
    );

    let outside = client
        .call_tool(
            CallToolRequestParams::new("propose_amendment").with_arguments(args(json!({
                "files": [{"path": "../outside.md", "content": "x\n"}],
                "summary": "Escape."
            }))),
        )
        .await
        .unwrap();
    assert_eq!(outside.is_error, Some(true));

    let resources = client.list_all_resources().await.unwrap();
    let topic = resources
        .iter()
        .find(|r| r.uri.ends_with("ops/deployment.md"))
        .expect("topic resource");
    assert_eq!(topic.title.as_deref(), Some("Deployment"));
    assert_eq!(topic.meta.as_ref().unwrap().0["kind"], json!("topic"));
    assert!(resources.iter().any(|r| r.uri.ends_with("OPERATIONS.md")));
    assert!(
        resources.iter().all(|r| !r.uri.contains("leak")
            && !r.uri.contains("linked")
            && !r.uri.contains("hard")),
        "{resources:?}"
    );
    let leaked = client
        .read_resource(ReadResourceRequestParams::new("crgp://context/ops/leak.md"))
        .await;
    assert!(leaked.is_err());
    assert!(resources.iter().any(|r| r.uri.ends_with("ORCHESTRATE.md")));
    let read = client
        .read_resource(ReadResourceRequestParams::new(topic.uri.clone()))
        .await
        .unwrap();
    assert_eq!(read.contents.len(), 1);

    let prompts = client.list_all_prompts().await.unwrap();
    let mut prompt_names: Vec<String> = prompts.iter().map(|p| p.name.to_string()).collect();
    prompt_names.sort();
    assert_eq!(prompt_names, vec!["amend", "prune"]);

    client.cancel().await.unwrap();
}

fn init_with_concurrency(concurrency: usize) -> tempfile::TempDir {
    let dir = init();
    let config = dir.path().join("crgp.toml");
    let text = std::fs::read_to_string(&config).unwrap().replace(
        "mcp_concurrency = 2",
        &format!("mcp_concurrency = {concurrency}"),
    );
    std::fs::write(&config, text).unwrap();
    dir
}

async fn client_for(root: &std::path::Path) -> rmcp::service::RunningService<rmcp::RoleClient, ()> {
    let root = root.to_path_buf();
    let transport = TokioChildProcess::new(
        tokio::process::Command::new(env!("CARGO_BIN_EXE_crgp")).configure(|cmd| {
            cmd.arg("--root")
                .arg(&root)
                .arg("serve")
                .env_remove("CRGP_ROOT");
        }),
    )
    .unwrap();
    ().serve(transport).await.unwrap()
}

#[tokio::test]
async fn audit_completes_with_a_single_permit() {
    let dir = init_with_concurrency(1);
    let client = client_for(dir.path()).await;
    let audit = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        client.call_tool(CallToolRequestParams::new("audit").with_arguments(args(json!({})))),
    )
    .await
    .expect("audit must not deadlock")
    .unwrap();
    assert_ne!(audit.is_error, Some(true), "{}", text_of(&audit));
    client.cancel().await.unwrap();
}

#[tokio::test]
async fn overlapping_audits_complete_with_two_permits() {
    let dir = init_with_concurrency(2);
    let client = client_for(dir.path()).await;
    let call =
        || client.call_tool(CallToolRequestParams::new("audit").with_arguments(args(json!({}))));
    let both = tokio::time::timeout(std::time::Duration::from_secs(20), async {
        tokio::join!(call(), call(), call())
    })
    .await
    .expect("overlapping audits must not deadlock");
    for result in [both.0, both.1, both.2] {
        assert_ne!(result.unwrap().is_error, Some(true));
    }
    let searched = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        client.call_tool(
            CallToolRequestParams::new("search").with_arguments(args(json!({"text": "rollback"}))),
        ),
    )
    .await
    .expect("later calls still run")
    .unwrap();
    assert_ne!(searched.is_error, Some(true));
    client.cancel().await.unwrap();
}

#[test]
fn a_slow_reader_applies_backpressure_instead_of_queuing_without_bound() {
    use std::io::{BufRead, BufReader, Write};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let dir = init();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_crgp"))
        .arg("--root")
        .arg(dir.path())
        .arg("serve")
        .env_remove("CRGP_ROOT")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let total = 4000;
    let finished = Arc::new(AtomicBool::new(false));
    let writer = {
        let finished = Arc::clone(&finished);
        std::thread::spawn(move || {
            let mut out = String::new();
            out.push_str("{\"jsonrpc\":\"2.0\",\"id\":0,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{},\"clientInfo\":{\"name\":\"slow\",\"version\":\"1\"}}}\n");
            out.push_str("{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n");
            stdin.write_all(out.as_bytes()).unwrap();
            for id in 1..=total {
                let line = format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"tools/call\",\"params\":{{\"name\":\"search\",\"arguments\":{{\"text\":\"rollback\"}}}}}}\n"
                );
                if stdin.write_all(line.as_bytes()).is_err() {
                    return;
                }
            }
            finished.store(true, Ordering::SeqCst);
            drop(stdin);
        })
    };
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(
        !finished.load(Ordering::SeqCst),
        "the server kept reading requests while nobody read its responses"
    );
    let reader = std::thread::spawn(move || {
        let mut responses = 0;
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if line.contains("\"id\"") {
                responses += 1;
            }
            if responses > total {
                break;
            }
        }
        responses
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while !finished.load(Ordering::SeqCst) && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(finished.load(Ordering::SeqCst), "the writer never finished");
    writer.join().unwrap();
    let responses = reader.join().unwrap();
    assert_eq!(responses, total + 1);
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn cancelled_requests_under_load_do_not_wedge_the_server() {
    use std::io::{BufRead, BufReader, Write};
    let dir = init_with_concurrency(1);
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_crgp"))
        .arg("--root")
        .arg(dir.path())
        .arg("serve")
        .env_remove("CRGP_ROOT")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let writer = std::thread::spawn(move || {
        let mut out = String::new();
        out.push_str("{\"jsonrpc\":\"2.0\",\"id\":0,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{},\"clientInfo\":{\"name\":\"cancel\",\"version\":\"1\"}}}\n");
        out.push_str("{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n");
        for id in 1..=60 {
            out.push_str(&format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"tools/call\",\"params\":{{\"name\":\"audit\",\"arguments\":{{}}}}}}\n"
            ));
            out.push_str(&format!(
                "{{\"jsonrpc\":\"2.0\",\"method\":\"notifications/cancelled\",\"params\":{{\"requestId\":{id}}}}}\n"
            ));
        }
        out.push_str("{\"jsonrpc\":\"2.0\",\"id\":999,\"method\":\"tools/call\",\"params\":{\"name\":\"search\",\"arguments\":{\"text\":\"rollback\"}}}\n");
        stdin.write_all(out.as_bytes()).unwrap();
        stdin
    });
    let (found, done) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if line.contains("\"id\":999") {
                let _ = found.send(line);
                break;
            }
        }
    });
    let line = done
        .recv_timeout(std::time::Duration::from_secs(60))
        .expect("the request after the cancelled ones is answered");
    assert!(line.contains("deployment"), "{line}");
    drop(writer.join().unwrap());
    let _ = child.kill();
    let _ = child.wait();
}

#[tokio::test]
async fn an_oversized_response_is_refused_with_an_error() {
    let dir = init();
    let config = dir.path().join("crgp.toml");
    let text = std::fs::read_to_string(&config)
        .unwrap()
        .replace("max_response_bytes = 8388608", "max_response_bytes = 1000");
    std::fs::write(&config, text).unwrap();
    let client = client_for(dir.path()).await;
    let read = client
        .call_tool(
            CallToolRequestParams::new("read_file")
                .with_arguments(args(json!({"path": "ops/deployment.md"}))),
        )
        .await;
    let err = read.expect_err("an oversized response is refused");
    assert!(err.to_string().contains("max_response_bytes"), "{err}");
    client.cancel().await.unwrap();
}

#[test]
fn timing_sensitive_a_duplicate_outstanding_request_id_is_refused_without_losing_the_first() {
    use std::io::{BufRead, BufReader, Write};
    let dir = init_with_concurrency(1);
    for n in 0..3000 {
        std::fs::write(
            dir.path().join(format!("ops/archive/2026-01-01-n{n}.md")),
            "---\ntitle: \"N\"\nkind: \"archive\"\npurpose: \"N.\"\nlast_verified: \"2026-01-01\"\n---\n\nN.\n",
        )
        .unwrap();
    }
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_crgp"))
        .arg("--root")
        .arg(dir.path())
        .arg("serve")
        .env_remove("CRGP_ROOT")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut out = String::new();
    out.push_str("{\"jsonrpc\":\"2.0\",\"id\":0,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{},\"clientInfo\":{\"name\":\"dup\",\"version\":\"1\"}}}\n");
    out.push_str("{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n");
    out.push_str("{\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"tools/call\",\"params\":{\"name\":\"audit\",\"arguments\":{}}}\n");
    out.push_str("{\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"tools/call\",\"params\":{\"name\":\"search\",\"arguments\":{\"text\":\"rollback\"}}}\n");
    out.push_str("{\"jsonrpc\":\"2.0\",\"id\":6,\"method\":\"tools/call\",\"params\":{\"name\":\"search\",\"arguments\":{\"text\":\"rollback\"}}}\n");
    stdin.write_all(out.as_bytes()).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut five = Vec::new();
    let mut six = false;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while (five.len() < 2 || !six) && std::time::Instant::now() < deadline {
        let Ok(line) = rx.recv_timeout(std::time::Duration::from_secs(5)) else {
            continue;
        };
        let value: Value = serde_json::from_str(&line).unwrap();
        match value["id"].as_i64() {
            Some(5) => five.push(value),
            Some(6) => six = true,
            _ => {}
        }
    }
    assert!(six, "the next request is still answered");
    assert_eq!(five.len(), 2, "{five:?}");
    let errors: Vec<&Value> = five.iter().filter(|v| v.get("error").is_some()).collect();
    let results: Vec<&Value> = five.iter().filter(|v| v.get("result").is_some()).collect();
    assert_eq!(errors.len(), 1, "{five:?}");
    assert_eq!(results.len(), 1, "{five:?}");
    assert!(
        errors[0]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("already in use")
    );
    assert!(
        results[0]["result"].to_string().contains("measures"),
        "{}",
        results[0]
    );
    drop(stdin);
    let _ = child.kill();
    let _ = child.wait();
}

#[tokio::test]
async fn timing_sensitive_a_pathological_proposal_does_not_hold_up_other_requests() {
    let dir = init_with_concurrency(2);
    let base: String = (0..30_000).map(|n| format!("- a{n}\n")).collect();
    std::fs::write(dir.path().join("ops/archive/2026-01-02-big.md"), {
        format!("---\ntitle: \"Big\"\nkind: \"archive\"\npurpose: \"Big.\"\nlast_verified: \"2026-01-02\"\n---\n\n{base}")
    })
    .unwrap();
    let client = client_for(dir.path()).await;
    let replacement: String = (0..30_000).map(|n| format!("- b{n}\n")).collect();
    let content = format!(
        "---\ntitle: \"Big\"\nkind: \"archive\"\npurpose: \"Big.\"\nlast_verified: \"2026-01-02\"\n---\n\n{replacement}"
    );
    let propose = client.call_tool(
        CallToolRequestParams::new("propose_amendment").with_arguments(args(json!({
            "files": [{"path": "ops/archive/2026-01-02-big.md", "content": content}],
            "summary": "Replace every line."
        }))),
    );
    let search = async {
        let started = std::time::Instant::now();
        let found = client
            .call_tool(
                CallToolRequestParams::new("search")
                    .with_arguments(args(json!({"text": "rollback"}))),
            )
            .await
            .unwrap();
        (started.elapsed(), found)
    };
    let (proposed, (waited, found)) =
        tokio::time::timeout(std::time::Duration::from_secs(60), async {
            tokio::join!(propose, search)
        })
        .await
        .expect("both requests finish within the bound");
    assert_ne!(proposed.unwrap().is_error, Some(true));
    assert_ne!(found.is_error, Some(true));
    assert!(waited < std::time::Duration::from_secs(20), "{waited:?}");
    client.cancel().await.unwrap();
}
