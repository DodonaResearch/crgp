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
    assert_eq!(listed[0]["id"], id.as_str());
    assert_eq!(listed[0]["status"], "proposed");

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
