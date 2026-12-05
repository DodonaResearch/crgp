use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use anyhow::Result;
use crgp_core::amend::{self, Store};
use crgp_core::check::check;
use crgp_core::config::Context;
use crgp_core::model::context_files;
use crgp_core::route::route;
use crgp_core::search::{Scopes, search};
use crgp_core::{audit, model};
use rmcp::handler::server::router::prompt::PromptRouter;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolResult, ContentBlock, Implementation, ListResourcesResult, MetaObject,
    PaginatedRequestParams, PromptMessage, ReadResourceRequestParams, ReadResourceResponse,
    ReadResourceResult, Resource, ResourceContents, Role, ServerCapabilities, ServerConfig,
};
use rmcp::model::{ClientNotification, ClientRequest, ServerResult};
use rmcp::model::{JsonRpcMessage, RequestId};
use rmcp::service::{
    NotificationContext, RequestContext, RxJsonRpcMessage, Service, TxJsonRpcMessage,
};
use rmcp::transport::Transport;
use rmcp::transport::async_rw::AsyncRwTransport;
use rmcp::{
    ErrorData, RoleServer, ServerHandler, ServiceExt, prompt, prompt_handler, prompt_router, tool,
    tool_handler, tool_router,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const SUMMARY_LIST_CHARS: usize = 200;
const LIST_FILES: usize = 20;

pub const RESOURCE_PREFIX: &str = "crgp://context/";

#[derive(Clone)]
pub struct CrgpServer {
    ctx: Arc<Context>,
    gate: Arc<Semaphore>,
    stats: Arc<Stats>,
    tool_router: ToolRouter<Self>,
    prompt_router: PromptRouter<Self>,
}

#[derive(Debug, Default)]
pub struct Stats {
    in_flight: AtomicUsize,
    peak: AtomicUsize,
}

pub struct Admitted {
    _permit: OwnedSemaphorePermit,
    stats: Arc<Stats>,
}

impl Drop for Admitted {
    fn drop(&mut self) {
        self.stats.in_flight.fetch_sub(1, Ordering::SeqCst);
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SearchArgs {
    #[schemars(
        description = "Case-insensitive text matched against titles, purposes, routes, repos and headings"
    )]
    pub text: String,
    #[serde(default)]
    #[schemars(description = "Search topic files (the default scope is topics and projects)")]
    pub topics: bool,
    #[serde(default)]
    #[schemars(description = "Search project files")]
    pub projects: bool,
    #[serde(default)]
    #[schemars(description = "Search dated archive records")]
    pub archive: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RouteArgs {
    #[schemars(description = "The task, in plain words")]
    pub task: String,
    #[serde(default)]
    #[schemars(description = "How many files to return (default 3)")]
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReadFileArgs {
    #[schemars(
        description = "Path of a context file relative to the context root, for example ops/deployment.md"
    )]
    pub path: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CheckArgs {
    #[serde(default)]
    #[schemars(description = "Treat warnings as errors")]
    pub strict: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct FileReplacement {
    #[schemars(
        description = "Context file path relative to the root; an existing file is replaced in full, a new path creates a file"
    )]
    pub path: String,
    #[schemars(description = "The complete new content of the file")]
    pub content: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ProposeArgs {
    #[schemars(description = "Full-file replacements or new files")]
    pub files: Vec<FileReplacement>,
    #[schemars(description = "Plain-language summary of the change, naming every removal")]
    pub summary: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListProposalsArgs {
    #[serde(default)]
    #[schemars(
        description = "Only list proposals in this state: proposed, applied, rejected or superseded"
    )]
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AmendArgs {
    #[serde(default)]
    #[schemars(description = "The new fact or decision to record")]
    pub fact: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PruneArgs {
    #[serde(default)]
    #[schemars(
        description = "Comma-separated context files to review; defaults to the files you opened for your task"
    )]
    pub files: Option<String>,
}

#[derive(Serialize)]
struct ProposalView {
    id: String,
    status: &'static str,
    date: String,
    decided: Option<String>,
    summary: String,
    files: Vec<String>,
    files_total: usize,
    added_lines: u64,
    removed_lines: u64,
    flags: Vec<String>,
}

fn json_result<T: Serialize>(value: &T) -> Result<CallToolResult, ErrorData> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
    Ok(CallToolResult::success(vec![ContentBlock::text(text)]))
}

async fn blocking<T, F>(work: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> crgp_core::Result<T> + Send + 'static,
{
    match tokio::task::spawn_blocking(work).await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(e)) => Err(e.to_string()),
        Err(e) => Err(format!("the request failed: {e}")),
    }
}

fn without_host(proposal: &crgp_core::amend::Proposal) -> serde_json::Value {
    let mut record = serde_json::to_value(proposal).unwrap_or_default();
    if let Some(object) = record.as_object_mut() {
        object.remove("host");
    }
    record
}

pub fn scrub(ctx: &Context, message: &str) -> String {
    let mut out = message.to_string();
    let state = ctx.state_dir().display().to_string();
    let roots = [
        ctx.resolved_root().display().to_string(),
        ctx.root.display().to_string(),
    ];
    out = out
        .replace(&format!("{state}/"), "<state folder>/")
        .replace(&state, "<state folder>");
    for root in roots {
        if root.is_empty() || root == "." {
            continue;
        }
        out = out
            .replace(&format!("{root}/"), "")
            .replace(&root, "<context root>");
    }
    out
}

fn tool_error(message: impl Into<String>) -> Result<CallToolResult, ErrorData> {
    Ok(CallToolResult::error(vec![ContentBlock::text(
        message.into(),
    )]))
}

#[tool_router]
impl CrgpServer {
    #[cfg(test)]
    pub async fn admit(&self) -> Admitted {
        let permit = Arc::clone(&self.gate)
            .acquire_owned()
            .await
            .expect("the request gate is never closed");
        self.admitted(permit)
    }

    pub async fn admit_unless_cancelled(
        &self,
        cancelled: &tokio_util::sync::CancellationToken,
    ) -> Option<Admitted> {
        tokio::select! {
            permit = Arc::clone(&self.gate).acquire_owned() => permit.ok().map(|p| self.admitted(p)),
            _ = cancelled.cancelled() => None,
        }
    }

    fn admitted(&self, permit: OwnedSemaphorePermit) -> Admitted {
        let now = self.stats.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        self.stats.peak.fetch_max(now, Ordering::SeqCst);
        Admitted {
            _permit: permit,
            stats: Arc::clone(&self.stats),
        }
    }

    fn fail(&self, message: impl Into<String>) -> Result<CallToolResult, ErrorData> {
        tool_error(scrub(&self.ctx, &message.into()))
    }

    #[cfg(test)]
    pub fn peak_in_flight(&self) -> usize {
        self.stats.peak.load(Ordering::SeqCst)
    }

    pub fn new(ctx: Context) -> Self {
        let permits = ctx.config.limits.mcp_concurrency.max(1);
        CrgpServer {
            ctx: Arc::new(ctx),
            gate: Arc::new(Semaphore::new(permits)),
            stats: Arc::new(Stats::default()),
            tool_router: Self::tool_router(),
            prompt_router: Self::prompt_router(),
        }
    }

    #[tool(
        name = "search",
        description = "Find context files for a task without loading them. Matches a case-insensitive substring against each file's title, purpose, routes, repos and headings. Returns paths, with the matching heading when the match was a heading."
    )]
    async fn search(
        &self,
        Parameters(args): Parameters<SearchArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let scopes = Scopes {
            topics: args.topics,
            projects: args.projects,
            archive: args.archive,
        };
        let ctx = Arc::clone(&self.ctx);
        match blocking(move || search(&ctx, &args.text, scopes)).await {
            Ok(hits) => json_result(&hits),
            Err(e) => self.fail(e),
        }
    }

    #[tool(
        name = "route",
        description = "Rank the topic and project files by how well a task's words match their routes, titles and purposes. Returns the top matches with their estimated load in tokens and whether the index plus those files exceeds the task load budget."
    )]
    async fn route(
        &self,
        Parameters(args): Parameters<RouteArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let ctx = Arc::clone(&self.ctx);
        match blocking(move || route(&ctx, &args.task, args.limit.unwrap_or(3))).await {
            Ok(plan) => json_result(&plan),
            Err(e) => self.fail(e),
        }
    }

    #[tool(
        name = "read_file",
        description = "Read one context file: the index, the orchestration file, or a file under the topics, projects or archive folders. Takes a path relative to the context root; absolute paths, '..' and symbolic links leaving the root are refused."
    )]
    async fn read_file(
        &self,
        Parameters(args): Parameters<ReadFileArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        match model::read_context_file(&self.ctx, &args.path) {
            Ok(text) => Ok(CallToolResult::success(vec![ContentBlock::text(text)])),
            Err(e) => self.fail(e.to_string()),
        }
    }

    #[tool(
        name = "check",
        description = "Validate the context: naming, frontmatter, routing rows, project listings, archive links, broken links, banned characters and likely secret values. Returns errors, warnings, measures and limits."
    )]
    async fn check(
        &self,
        Parameters(args): Parameters<CheckArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let ctx = Arc::clone(&self.ctx);
        match blocking(move || check(&ctx, crgp_core::check::today())).await {
            Ok(report) => {
                let report = if args.strict { report.strict() } else { report };
                json_result(&report)
            }
            Err(e) => self.fail(e),
        }
    }

    #[tool(
        name = "audit",
        description = "Report the context's measures (index size, task load, freshness, amendment flow) against its limits, with a status for each."
    )]
    async fn audit(&self) -> Result<CallToolResult, ErrorData> {
        let ctx = Arc::clone(&self.ctx);
        match blocking(move || audit::audit(&ctx, &jiff::ZonedDateTime::now())).await {
            Ok(report) => json_result(&report),
            Err(e) => self.fail(e),
        }
    }

    #[tool(
        name = "propose_amendment",
        description = "Propose a change to the context as full-file replacements or new files, with a plain-language summary. Writes a proposal (a unified patch, a JSON record and a Markdown summary) for a steward to review. It never applies the change: only a steward can apply or reject a proposal, from the command line."
    )]
    async fn propose_amendment(
        &self,
        Parameters(args): Parameters<ProposeArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        if args.files.is_empty() {
            return self.fail("give at least one file");
        }
        let replacements: Vec<(String, String)> = args
            .files
            .into_iter()
            .map(|f| (f.path, f.content))
            .collect();
        let ctx = Arc::clone(&self.ctx);
        let summary = args.summary;
        let proposed = blocking(move || {
            amend::propose_replacements(
                &ctx,
                &replacements,
                Some(&summary),
                &jiff::ZonedDateTime::now(),
            )
        })
        .await;
        match proposed {
            Ok(made) => json_result(&serde_json::json!({
                "proposal": without_host(&made.proposal),
                "check_errors": made.check.errors,
                "next_step": format!("A steward reviews it with: crgp review show {}", made.proposal.id),
            })),
            Err(e) => self.fail(e),
        }
    }

    #[tool(
        name = "list_proposals",
        description = "List the amendment proposals and their states (proposed, applied, rejected, superseded). Read only."
    )]
    async fn list_proposals(
        &self,
        Parameters(args): Parameters<ListProposalsArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let (all, unreadable) = match Store::new(&self.ctx).list_report() {
            Ok(found) => found,
            Err(e) => return self.fail(e.to_string()),
        };
        let wanted = args
            .status
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let views: Vec<ProposalView> = all
            .into_iter()
            .filter(|p| wanted.is_none_or(|w| p.status.as_str() == w))
            .map(|p| ProposalView {
                status: p.status.as_str(),
                flags: p.flags().to_vec(),
                id: p.id,
                date: p.date,
                decided: p.decided,
                summary: p
                    .summary
                    .lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(SUMMARY_LIST_CHARS)
                    .collect(),
                files_total: p.files.len(),
                files: p.files.into_iter().take(LIST_FILES).collect(),
                added_lines: p.added_lines,
                removed_lines: p.removed_lines,
            })
            .collect();
        let unreadable: Vec<serde_json::Value> = unreadable
            .into_iter()
            .map(|(id, problem)| serde_json::json!({"id": id, "problem": scrub(&self.ctx, &problem)}))
            .collect();
        json_result(&serde_json::json!({"proposals": views, "unreadable": unreadable}))
    }
}

#[prompt_router]
impl CrgpServer {
    #[prompt(
        name = "amend",
        description = "How to record a new fact or decision in the context as an amendment"
    )]
    async fn amend(&self, Parameters(args): Parameters<AmendArgs>) -> Vec<PromptMessage> {
        let fact = args
            .fact
            .filter(|f| !f.trim().is_empty())
            .map(|f| format!("The fact to record: {f}\n\n"))
            .unwrap_or_default();
        vec![PromptMessage::new_text(
            Role::User,
            amend_text(&self.ctx, &fact),
        )]
    }

    #[prompt(
        name = "prune",
        description = "Find stale or duplicated text in the context files you opened, and propose its removal"
    )]
    async fn prune(&self, Parameters(args): Parameters<PruneArgs>) -> Vec<PromptMessage> {
        let files = args
            .files
            .filter(|f| !f.trim().is_empty())
            .map(|f| format!("Review these files: {f}.\n\n"))
            .unwrap_or_default();
        vec![PromptMessage::new_text(
            Role::User,
            prune_text(&self.ctx, &files),
        )]
    }
}

fn amend_text(ctx: &Context, fact: &str) -> String {
    format!(
        "{fact}Record this in the context as an amendment.\n\n\
1. Read the routing index ({index}) with read_file, or call route with a short description of the fact, to find the one topic file that should hold it. Every fact has exactly one home.\n\
2. Read that file with read_file. Make the smallest precise edit in the right section; do not rewrite or reorder unrelated text.\n\
3. Prune as you add: remove or shorten anything in the same file that the new fact makes stale, superseded or duplicated, and move finished dated records to {archive}/.\n\
4. Never write a secret value. Record only where a secret is kept.\n\
5. Change last_verified in the frontmatter only if you checked the whole file against reality.\n\
6. A genuinely new topic needs a new file under {topics}/ with full frontmatter (title, kind, purpose, routes, last_verified) and a row in the routing table of {index}. A new project file under {projects}/ must be listed in {index} by name in backticks.\n\
7. Call propose_amendment with the complete new content of every file you changed and a plain-language summary that names every removal.\n\
8. Stop there. A steward reviews and applies the proposal from the command line; you cannot apply it.",
        index = ctx.index(),
        topics = ctx.topics_dir(),
        projects = ctx.projects_dir(),
        archive = ctx.archive_dir(),
    )
}

fn prune_text(ctx: &Context, files: &str) -> String {
    format!(
        "{files}Look for text to remove in the context files you opened for this task.\n\n\
* Stale: facts the estate no longer matches, such as retired services, old versions, finished migrations or past dates presented as plans.\n\
* Duplicated: a fact stated in more than one file. Keep it in the file the routing index ({index}) names for that topic and replace the other copies with a one-line pointer.\n\
* Dated records: run logs, audits and one-off results that are no longer standing facts belong in {archive}/, linked in one line from the topic file.\n\
* Narrative: session history where a distilled rule or fact would do.\n\n\
Only remove what the evidence shows is stale or duplicated; if you are unsure, leave it and mention it in your summary. Then call propose_amendment with the complete new content of each changed file and a summary that names every removal. A steward decides whether it is applied.",
        index = ctx.index(),
        archive = ctx.archive_dir(),
    )
}

fn resource_for(file: &model::ContextFile) -> Resource {
    let mut meta = serde_json::Map::new();
    meta.insert("kind".into(), file.kind.as_str().into());
    meta.insert("path".into(), file.path.clone().into());
    meta.insert("tokens".into(), file.tokens.into());
    if let Some(p) = &file.purpose {
        meta.insert("purpose".into(), p.clone().into());
    }
    if let Some(lv) = &file.last_verified {
        meta.insert("last_verified".into(), lv.clone().into());
    }
    if !file.routes.is_empty() {
        meta.insert("routes".into(), file.routes.clone().into());
    }
    let mut resource = Resource::new(format!("{RESOURCE_PREFIX}{}", file.path), file.path.clone())
        .with_mime_type("text/markdown")
        .with_meta(MetaObject(meta));
    if let Some(t) = &file.title {
        resource = resource.with_title(t.clone());
    }
    let description = match (&file.purpose, file.kind.as_str()) {
        (Some(p), kind) => format!("{p} ({kind})"),
        (None, kind) => format!("The context's {kind} file"),
    };
    resource.with_description(description)
}

#[tool_handler(router = self.tool_router)]
#[prompt_handler(router = self.prompt_router)]
impl ServerHandler for CrgpServer {
    fn get_info(&self) -> ServerConfig {
        let mut info = ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_prompts()
                .enable_resources()
                .build(),
        );
        info.server_info = Implementation::new("crgp", env!("CARGO_PKG_VERSION"));
        info.instructions = Some(format!(
            "This server gives read access to a CRGP context and lets you propose changes to it. Start with the routing index ({index}) or the route tool, then read only the files your task needs. Record new facts with propose_amendment; a steward applies or rejects proposals from the command line, so no tool here can change the context directly.",
            index = self.ctx.index()
        ));
        info
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        let files =
            context_files(&self.ctx).map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        Ok(ListResourcesResult::with_all_items(
            files.iter().map(resource_for).collect(),
        ))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        let rel = request
            .uri
            .strip_prefix(RESOURCE_PREFIX)
            .ok_or_else(|| ErrorData::resource_not_found("not a crgp context resource", None))?;
        let text = model::read_context_file(&self.ctx, rel)
            .map_err(|e| ErrorData::resource_not_found(scrub(&self.ctx, &e.to_string()), None))?;
        Ok(ReadResourceResult::new(vec![
            ResourceContents::text(text, request.uri.clone()).with_mime_type("text/markdown"),
        ])
        .into())
    }
}

pub fn queue_bound(ctx: &Context) -> usize {
    ctx.config.limits.mcp_concurrency.saturating_mul(2).max(2)
}

#[derive(Default)]
struct Slot {
    permit: Option<OwnedSemaphorePermit>,
    handler_done: bool,
    cancelled: bool,
}

#[derive(Clone, Default)]
pub struct Tracker {
    slots: Arc<std::sync::Mutex<std::collections::HashMap<RequestId, Slot>>>,
}

impl Tracker {
    fn with<R>(&self, f: impl FnOnce(&mut std::collections::HashMap<RequestId, Slot>) -> R) -> R {
        f(&mut self.slots.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn try_admit(
        &self,
        id: RequestId,
        permit: OwnedSemaphorePermit,
    ) -> std::result::Result<(), OwnedSemaphorePermit> {
        self.with(|m| {
            if m.contains_key(&id) {
                return Err(permit);
            }
            m.insert(
                id,
                Slot {
                    permit: Some(permit),
                    ..Slot::default()
                },
            );
            Ok(())
        })
    }

    fn take(&self, id: &RequestId) -> Option<OwnedSemaphorePermit> {
        self.with(|m| m.remove(id).and_then(|s| s.permit))
    }

    fn handler_done(&self, id: &RequestId) {
        self.with(|m| {
            let release = match m.get_mut(id) {
                Some(slot) => {
                    slot.handler_done = true;
                    slot.cancelled
                }
                None => false,
            };
            if release {
                m.remove(id);
            }
        });
    }

    fn cancelled(&self, id: &RequestId) {
        self.with(|m| {
            let release = match m.get_mut(id) {
                Some(slot) => {
                    slot.cancelled = true;
                    slot.handler_done
                }
                None => false,
            };
            if release {
                m.remove(id);
            }
        });
    }
}

pub struct Bounded<T> {
    inner: T,
    slots: Arc<Semaphore>,
    tracker: Tracker,
}

impl<T> Bounded<T> {
    pub fn new(inner: T, bound: usize, tracker: Tracker) -> Self {
        Bounded {
            inner,
            slots: Arc::new(Semaphore::new(bound.max(1))),
            tracker,
        }
    }
}

pub struct Guarded {
    inner: CrgpServer,
    tracker: Tracker,
    max_response_bytes: u64,
}

impl Guarded {
    pub fn new(inner: CrgpServer, tracker: Tracker) -> Self {
        let max_response_bytes = inner.ctx.config.limits.max_response_bytes;
        Guarded {
            inner,
            tracker,
            max_response_bytes,
        }
    }
}

impl Service<RoleServer> for Guarded {
    async fn handle_request(
        &self,
        request: ClientRequest,
        context: RequestContext<RoleServer>,
    ) -> Result<ServerResult, ErrorData> {
        let id = context.id.clone();
        let cancelled = context.ct.clone();
        let outcome = async {
            let Some(_admitted) = self.inner.admit_unless_cancelled(&cancelled).await else {
                return Err(ErrorData::internal_error("the request was cancelled", None));
            };
            let result = Service::handle_request(&self.inner, request, context).await?;
            let size = serde_json::to_vec(&result)
                .map(|v| v.len() as u64)
                .unwrap_or(u64::MAX);
            if size > self.max_response_bytes {
                return Err(ErrorData::internal_error(
                    format!(
                        "the response would be {size} bytes, over limits.max_response_bytes ({})",
                        self.max_response_bytes
                    ),
                    None,
                ));
            }
            Ok(result)
        }
        .await;
        self.tracker.handler_done(&id);
        outcome
    }

    async fn handle_notification(
        &self,
        notification: ClientNotification,
        context: NotificationContext<RoleServer>,
    ) -> Result<(), ErrorData> {
        Service::handle_notification(&self.inner, notification, context).await
    }

    fn get_info(&self) -> ServerConfig {
        Service::get_info(&self.inner)
    }

    fn supported_protocol_versions(
        &self,
    ) -> std::borrow::Cow<'static, [rmcp::model::ProtocolVersion]> {
        Service::supported_protocol_versions(&self.inner)
    }
}

fn cancelled_id(message: &RxJsonRpcMessage<RoleServer>) -> Option<RequestId> {
    let JsonRpcMessage::Notification(notification) = message else {
        return None;
    };
    let value = serde_json::to_value(notification).ok()?;
    if value.get("method")?.as_str()? != "notifications/cancelled" {
        return None;
    }
    serde_json::from_value(value.get("params")?.get("requestId")?.clone()).ok()
}

impl<T> Transport<RoleServer> for Bounded<T>
where
    T: Transport<RoleServer>,
{
    type Error = T::Error;

    fn send(
        &mut self,
        item: TxJsonRpcMessage<RoleServer>,
    ) -> impl std::future::Future<Output = std::result::Result<(), Self::Error>> + Send + 'static
    {
        let id = match &item {
            JsonRpcMessage::Response(r) => Some(r.id.clone()),
            JsonRpcMessage::Error(e) => e.id.clone(),
            _ => None,
        };
        let permit = id.and_then(|id| self.tracker.take(&id));
        let sending = self.inner.send(item);
        async move {
            let result = sending.await;
            drop(permit);
            result
        }
    }

    async fn receive(&mut self) -> Option<RxJsonRpcMessage<RoleServer>> {
        loop {
            let permit = Arc::clone(&self.slots).acquire_owned().await.ok()?;
            let message = self.inner.receive().await?;
            if let JsonRpcMessage::Request(request) = &message {
                let id = request.id.clone();
                if let Err(permit) = self.tracker.try_admit(id.clone(), permit) {
                    drop(permit);
                    let reply = JsonRpcMessage::error(
                        ErrorData::invalid_request(
                            format!("request id {id} is already in use by an outstanding request"),
                            None,
                        ),
                        Some(id),
                    );
                    let _ = self.inner.send(reply).await;
                    continue;
                }
            } else if let Some(id) = cancelled_id(&message) {
                self.tracker.cancelled(&id);
            }
            return Some(message);
        }
    }

    fn close(
        &mut self,
    ) -> impl std::future::Future<Output = std::result::Result<(), Self::Error>> + Send {
        self.inner.close()
    }
}

pub async fn serve(ctx: Context) -> Result<()> {
    let bound = queue_bound(&ctx);
    let (stdin, stdout) = rmcp::transport::stdio();
    let tracker = Tracker::default();
    let transport = Bounded::new(
        AsyncRwTransport::new_server(stdin, stdout),
        bound,
        tracker.clone(),
    );
    let service = Guarded::new(CrgpServer::new(ctx), tracker)
        .serve(transport)
        .await?;
    service.waiting().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(dir: &std::path::Path, concurrency: usize) -> CrgpServer {
        crgp_core::scaffold::init(dir, false, crgp_core::check::today()).unwrap();
        let mut config = crgp_core::Config::load(dir).unwrap();
        config.limits.mcp_concurrency = concurrency;
        CrgpServer::new(Context::with_config(dir, config).unwrap())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn concurrent_calls_are_admitted_two_at_a_time() {
        let dir = tempfile::tempdir().unwrap();
        let server = Arc::new(server(dir.path(), 2));
        let mut tasks = Vec::new();
        for n in 0..32 {
            let server = Arc::clone(&server);
            tasks.push(tokio::spawn(async move {
                if n % 2 == 0 {
                    let _admitted = server.admit().await;
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                    true
                } else {
                    let args = SearchArgs {
                        text: "rollback".into(),
                        topics: false,
                        projects: false,
                        archive: false,
                    };
                    server.search(Parameters(args)).await.is_ok()
                }
            }));
        }
        for task in tasks {
            assert!(task.await.unwrap());
        }
        assert!(server.peak_in_flight() >= 1);
        assert!(server.peak_in_flight() <= 2, "{}", server.peak_in_flight());
    }

    #[tokio::test]
    async fn a_cancelled_request_keeps_its_slot_until_the_handler_finishes() {
        let gate = Arc::new(Semaphore::new(1));
        let tracker = Tracker::default();
        let id = RequestId::Number(7);
        assert!(
            tracker
                .try_admit(id.clone(), Arc::clone(&gate).acquire_owned().await.unwrap())
                .is_ok()
        );
        tracker.cancelled(&id);
        assert_eq!(gate.available_permits(), 0);
        tracker.handler_done(&id);
        assert_eq!(gate.available_permits(), 1);

        let other = RequestId::Number(8);
        assert!(
            tracker
                .try_admit(
                    other.clone(),
                    Arc::clone(&gate).acquire_owned().await.unwrap()
                )
                .is_ok()
        );
        tracker.handler_done(&other);
        assert_eq!(gate.available_permits(), 0);
        drop(tracker.take(&other));
        assert_eq!(gate.available_permits(), 1);

        let roomy = Arc::new(Semaphore::new(2));
        let same = RequestId::Number(9);
        assert!(
            tracker
                .try_admit(
                    same.clone(),
                    Arc::clone(&roomy).acquire_owned().await.unwrap()
                )
                .is_ok()
        );
        let refused = tracker.try_admit(
            same.clone(),
            Arc::clone(&roomy).acquire_owned().await.unwrap(),
        );
        assert!(refused.is_err());
        drop(refused);
        assert_eq!(roomy.available_permits(), 1);
        tracker.handler_done(&same);
        drop(tracker.take(&same));
        assert_eq!(roomy.available_permits(), 2);
    }

    #[tokio::test]
    async fn waiting_for_a_permit_stops_when_the_request_is_cancelled() {
        let dir = tempfile::tempdir().unwrap();
        let server = server(dir.path(), 1);
        let _held = server.admit().await;
        let token = tokio_util::sync::CancellationToken::new();
        token.cancel();
        let waited = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            server.admit_unless_cancelled(&token),
        )
        .await
        .expect("a cancelled wait returns promptly");
        assert!(waited.is_none());
    }

    #[tokio::test]
    async fn an_over_budget_context_is_refused_with_a_clear_error() {
        let dir = tempfile::tempdir().unwrap();
        crgp_core::scaffold::init(dir.path(), false, crgp_core::check::today()).unwrap();
        let mut config = crgp_core::Config::load(dir.path()).unwrap();
        config.limits.max_context_bytes = 16;
        let server = CrgpServer::new(Context::with_config(dir.path(), config).unwrap());
        let args = SearchArgs {
            text: "rollback".into(),
            topics: false,
            projects: false,
            archive: false,
        };
        let result = server.search(Parameters(args)).await.unwrap();
        assert_eq!(result.is_error, Some(true));
        let text: String = result
            .content
            .iter()
            .filter_map(|c| c.as_text().map(|t| t.text.clone()))
            .collect();
        assert!(text.contains("max_context_bytes"), "{text}");
        let long = RouteArgs {
            task: "x".repeat(2000),
            limit: None,
        };
        let result = server.route(Parameters(long)).await.unwrap();
        assert_eq!(result.is_error, Some(true));
    }
}
