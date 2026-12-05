use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context as _, Result};
use clap::{Parser, Subcommand};
use crgp_core::amend::{self, Store};
use crgp_core::check::{Report, check};
use crgp_core::config::{Context, discover_root, expand_tilde};
use crgp_core::route::route;
use crgp_core::search::{Scopes, search};
use crgp_core::text::{escape_line, escape_terminal, thousands};
use crgp_core::{audit, scaffold};
use jiff::ZonedDateTime;

#[derive(Parser)]
#[command(
    name = "crgp",
    version,
    about = "Reference implementation of the Context Routing Governance Protocol (CRGP)",
    long_about = "Route agents to the context their task needs, check and audit that context, and govern every change to it through proposals a steward approves."
)]
struct Cli {
    #[arg(
        long,
        global = true,
        env = "CRGP_ROOT",
        value_name = "DIR",
        help = "Context root (otherwise CRGP_ROOT, the nearest folder upwards holding crgp.toml, or the current folder)"
    )]
    root: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Scaffold a minimal conforming context")]
    Init {
        #[arg(
            value_name = "DIR",
            help = "Folder to create the context in (default: the context root or the current folder)"
        )]
        dir: Option<PathBuf>,
        #[arg(long, help = "Overwrite files that already exist")]
        force: bool,
    },
    #[command(about = "Validate the context; exits 1 on any error")]
    Check {
        #[arg(long, help = "Print the report as JSON")]
        json: bool,
        #[arg(long, help = "Treat warnings as errors")]
        strict: bool,
    },
    #[command(about = "Find the context files for a task without loading them")]
    Search {
        #[arg(
            value_name = "TEXT",
            help = "Case-insensitive text to match against titles, purposes, routes, repos and headings"
        )]
        text: String,
        #[arg(long, help = "Search topic files")]
        topics: bool,
        #[arg(long, help = "Search project files")]
        projects: bool,
        #[arg(long, help = "Search archive records")]
        archive: bool,
        #[arg(long, help = "Print the matches as JSON")]
        json: bool,
    },
    #[command(about = "Report the context's measures against its limits")]
    Audit {
        #[arg(long, help = "Print the audit as JSON")]
        json: bool,
    },
    #[command(about = "Rank the topic files for a task and estimate its load")]
    Route {
        #[arg(value_name = "TASK", required = true, num_args = 1.., help = "The task, in plain words")]
        task: Vec<String>,
        #[arg(long, default_value_t = 3, help = "How many files to show")]
        limit: usize,
        #[arg(long, help = "Print the plan as JSON")]
        json: bool,
    },
    #[command(about = "Propose an amendment from a working copy of the context")]
    Propose {
        #[arg(
            long = "from",
            value_name = "DIR",
            help = "Working copy with the same layout as the context"
        )]
        from: PathBuf,
        #[arg(
            long,
            value_name = "TEXT",
            help = "Plain-language summary, naming every removal"
        )]
        summary: Option<String>,
        #[arg(long, help = "Print the proposal record as JSON")]
        json: bool,
    },
    #[command(about = "List, show, apply or reject proposals (steward only)")]
    Review {
        #[command(subcommand)]
        action: Option<Review>,
    },
    #[command(about = "Run the MCP server over stdio")]
    Serve,
}

#[derive(Subcommand)]
enum Review {
    #[command(about = "List every proposal and its status")]
    List,
    #[command(about = "Print a proposal's summary and patch")]
    Show { id: String },
    #[command(about = "Apply a proposal after a trial check")]
    Apply { id: String },
    #[command(about = "Reject a proposal")]
    Reject { id: String },
    #[command(about = "Supersede stalled proposals whose patch no longer applies")]
    Sweep,
    #[command(about = "Recover from an interrupted apply recorded in the journal")]
    Recover,
}

const SUMMARY_SHOWN: usize = 4000;

pub fn run() -> Result<ExitCode> {
    let cli = Cli::parse();
    let root = cli.root.as_deref();
    match cli.command {
        Command::Init { dir, force } => init(root, dir.as_deref(), force),
        Command::Check { json, strict } => run_check(&open(root)?, json, strict),
        Command::Search {
            text,
            topics,
            projects,
            archive,
            json,
        } => run_search(
            &open(root)?,
            &text,
            Scopes {
                topics,
                projects,
                archive,
            },
            json,
        ),
        Command::Audit { json } => run_audit(&open(root)?, json),
        Command::Route { task, limit, json } => {
            run_route(&open(root)?, &task.join(" "), limit, json)
        }
        Command::Propose {
            from,
            summary,
            json,
        } => run_propose(&open(root)?, &from, summary.as_deref(), json),
        Command::Review { action } => run_review(&open(root)?, action.unwrap_or(Review::List)),
        Command::Serve => {
            let ctx = open(root)?;
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .context("starting the async runtime")?;
            runtime.block_on(crate::mcp::serve(ctx))?;
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn open(root: Option<&Path>) -> Result<Context> {
    let dir = discover_root(root)?;
    if !dir.is_dir() {
        anyhow::bail!("context root {} is not a folder", dir.display());
    }
    Ok(Context::open(dir)?)
}

fn now() -> ZonedDateTime {
    ZonedDateTime::now()
}

fn init(root: Option<&Path>, dir: Option<&Path>, force: bool) -> Result<ExitCode> {
    let dir = match dir {
        Some(d) => expand_tilde(d),
        None => discover_root(root)?,
    };
    let today = now().date();
    let written = scaffold::init(&dir, force, today)?;
    for path in &written {
        println!("created  {}", path.display());
    }
    let ctx = Context::open(&dir)?;
    let report = check(&ctx, today)?;
    println!(
        "crgp init: {} file(s); check reports {} error(s), {} warning(s)",
        written.len(),
        report.errors.len(),
        report.warnings.len()
    );
    Ok(if report.ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

fn print_report(report: &Report) {
    for e in &report.errors {
        println!("error    {}", escape_line(e));
    }
    for w in &report.warnings {
        println!("warning  {}", escape_line(w));
    }
    println!(
        "crgp check: {} error(s), {} warning(s)",
        report.errors.len(),
        report.warnings.len()
    );
    let m = &report.measures;
    let route = escape_line(m.task_load_max_route.as_deref().unwrap_or("none"));
    for (k, v) in [
        ("index_lines", thousands(m.index_lines)),
        ("index_tokens", thousands(m.index_tokens)),
        ("task_load_max_tokens", thousands(m.task_load_max_tokens)),
        ("task_load_max_route", route.to_string()),
        ("routes_over_budget", thousands(m.routes_over_budget)),
        ("files", thousands(m.files)),
        (
            "files_with_frontmatter",
            thousands(m.files_with_frontmatter),
        ),
        ("standing_files", thousands(m.standing_files)),
        ("stale_files", thousands(m.stale_files)),
    ] {
        println!("  {k}: {v}");
    }
}

fn run_check(ctx: &Context, json: bool, strict: bool) -> Result<ExitCode> {
    let mut report = check(ctx, now().date())?;
    if strict {
        report = report.strict();
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print_report(&report);
    }
    Ok(if report.ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

fn run_search(ctx: &Context, text: &str, scopes: Scopes, json: bool) -> Result<ExitCode> {
    let result = search(ctx, text, scopes)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else {
        for hit in result.hits {
            match hit.heading {
                Some(h) => println!("{}\t{}", escape_line(&hit.path), escape_line(&h)),
                None => println!("{}", escape_line(&hit.path)),
            }
        }
        if result.truncated {
            eprintln!(
                "crgp: results truncated at {} (limits.max_search_results)",
                ctx.config.limits.max_search_results
            );
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn run_audit(ctx: &Context, json: bool) -> Result<ExitCode> {
    let report = audit::audit(ctx, &now())?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(ExitCode::SUCCESS);
    }
    println!(
        "CRGP audit of {} on {} (specification {})",
        escape_line(&ctx.root.display().to_string()),
        report.date,
        crgp_core::SPEC_VERSION
    );
    println!();
    let headers = ["Measure", "Value", "Limit", "Status"];
    let cells: Vec<[String; 4]> = report
        .rows
        .iter()
        .map(|r| {
            [
                r.measure.clone(),
                escape_line(&r.value),
                r.limit.clone(),
                r.status.as_str().to_string(),
            ]
        })
        .collect();
    let mut widths = headers.map(|h| h.chars().count());
    for row in &cells {
        for (i, c) in row.iter().enumerate() {
            widths[i] = widths[i].max(c.chars().count());
        }
    }
    let line = |row: [&str; 4]| {
        let parts: Vec<String> = row
            .iter()
            .enumerate()
            .map(|(i, c)| format!("{c:<w$}", w = widths[i]))
            .collect();
        println!("{}", parts.join("  ").trim_end());
    };
    line(headers);
    line(widths.map(|w| "-".repeat(w)).each_ref().map(String::as_str));
    for row in &cells {
        line(row.each_ref().map(String::as_str));
    }
    println!();
    println!(
        "Check: {} error(s), {} warning(s). Run crgp check for the details.",
        report.errors, report.warnings
    );
    Ok(ExitCode::SUCCESS)
}

fn run_route(ctx: &Context, task: &str, limit: usize, json: bool) -> Result<ExitCode> {
    let plan = route(ctx, task, limit)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&plan)?);
        return Ok(ExitCode::SUCCESS);
    }
    if plan.matches.is_empty() {
        println!(
            "No topic file matches {}. Read {} and its routing table.",
            escape_line(task),
            escape_line(&plan.index)
        );
        return Ok(ExitCode::SUCCESS);
    }
    println!(
        "Read {} ({} tokens), then:",
        escape_line(&plan.index),
        thousands(plan.index_tokens)
    );
    for m in &plan.matches {
        let label = m.row.as_deref().or(m.title.as_deref()).unwrap_or("");
        println!(
            "  {:>3}  {:>7} tokens  {}  {}",
            m.score,
            thousands(m.tokens),
            escape_line(&m.path),
            escape_line(label)
        );
    }
    let first = plan.index_tokens + plan.matches[0].tokens;
    println!(
        "Load: index plus the top file {} tokens; index plus all {} shown {} tokens; budget {}.",
        thousands(first),
        plan.matches.len(),
        thousands(plan.total_tokens),
        thousands(plan.budget)
    );
    if plan.truncated {
        println!(
            "note     more files matched; showing {} (limits.max_route_results caps --limit)",
            plan.matches.len()
        );
    }
    if plan.over_budget {
        println!(
            "warning  loading the index and every file shown exceeds the task load budget; open only what the task needs"
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn run_propose(ctx: &Context, from: &Path, summary: Option<&str>, json: bool) -> Result<ExitCode> {
    let from = expand_tilde(from);
    if !from.is_dir() {
        anyhow::bail!("working copy {} is not a folder", from.display());
    }
    let now = now();
    let made = amend::propose_from_dir(ctx, &from, summary, &now)?;
    let p = &made.proposal;
    if json {
        println!("{}", serde_json::to_string_pretty(p)?);
    } else {
        println!(
            "Proposal {} written to {} (+{} -{} lines, {}).",
            p.id,
            Store::new(ctx).proposals_dir().display(),
            p.added_lines,
            p.removed_lines,
            escape_line(&p.files.join(", "))
        );
        for f in p.flags() {
            println!("flag     {}", escape_line(f));
        }
        for e in &made.check.errors {
            println!("error    {}", escape_line(e));
        }
        println!("A steward reviews it with: crgp review show {}", p.id);
    }
    Ok(ExitCode::SUCCESS)
}

fn report_sweep(swept: &amend::Sweep, to_stderr: bool) {
    let mut lines: Vec<String> = swept
        .superseded
        .iter()
        .map(|id| format!("Proposal {id} stalled and no longer applies; marked superseded. Its notes stay open."))
        .collect();
    lines.extend(swept.skipped.iter().map(|(id, why)| {
        format!(
            "Proposal {id} stalled but could not be evaluated ({}); left as proposed.",
            escape_line(why)
        )
    }));
    for line in lines {
        if to_stderr {
            eprintln!("crgp: {line}");
        } else {
            println!("{line}");
        }
    }
}

fn run_review(ctx: &Context, action: Review) -> Result<ExitCode> {
    let now = now();
    if let Review::Recover = action {
        let done = amend::recover(ctx, &now)?;
        for id in &done.restored {
            println!("Restored the files {id} had touched from its backups; it stays proposed.");
        }
        for (id, decision) in &done.finished {
            println!("Finished recording {id} as {}.", decision.as_str());
        }
        for id in &done.discarded {
            println!("Discarded the staged files of {id}; nothing had been changed.");
        }
        for (id, problems) in &done.unresolved {
            println!("Could not recover {id} safely; the journal is kept:");
            for p in problems {
                println!("  {}", escape_line(p));
            }
        }
        if done.restored.is_empty()
            && done.finished.is_empty()
            && done.discarded.is_empty()
            && done.unresolved.is_empty()
        {
            println!("Nothing to recover.");
        }
        return Ok(if done.unresolved.is_empty() {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        });
    }
    let swept = match amend::sweep(ctx, &now) {
        Ok(swept) => swept,
        Err(crgp_core::Error::Refused(msg)) if !matches!(action, Review::Sweep) => {
            println!("warning  {}", escape_terminal(&msg));
            amend::Sweep::default()
        }
        Err(e) => return Err(e.into()),
    };
    report_sweep(&swept, false);
    let store = Store::new(ctx);
    match action {
        Review::List => {
            let (all, unreadable) = store.list_report()?;
            if all.is_empty() && unreadable.is_empty() {
                println!("No proposals.");
            }
            for (id, problem) in &unreadable {
                println!("{}  unreadable  {}", escape_line(id), escape_line(problem));
            }
            for p in all {
                println!(
                    "{}  {:<10}  +{} -{}  {}",
                    p.id,
                    p.status.as_str(),
                    p.added_lines,
                    p.removed_lines,
                    escape_line(p.headline())
                );
            }
        }
        Review::Recover => {}
        Review::Sweep => {
            if swept.superseded.is_empty() && swept.skipped.is_empty() {
                println!("No stalled proposals to supersede.");
            }
        }
        Review::Show { id } => {
            let p = store.load(&id)?;
            let rule = "=".repeat(72);
            println!("{rule}");
            println!(
                "CRGP PROPOSAL {} | {} | {} | +{} -{} lines",
                p.id,
                p.status.as_str(),
                escape_line(&p.date),
                p.added_lines,
                p.removed_lines
            );
            println!("{rule}");
            if let Some(d) = &p.decided {
                println!("Decided: {}", escape_line(d));
            }
            println!("Files:");
            for f in &p.files {
                println!("  - {}", escape_line(f));
            }
            for f in p.flags() {
                println!("WARNING: {}", escape_line(f));
            }
            println!();
            println!("Summary written by the proposer (quoted):");
            let summary: String = p.summary.chars().take(SUMMARY_SHOWN).collect();
            for line in summary.lines() {
                println!("  > {}", escape_line(line));
            }
            if p.summary.chars().count() > SUMMARY_SHOWN {
                println!(
                    "  [summary truncated at {SUMMARY_SHOWN} characters; the full text is in the proposal record]"
                );
            }
            println!();
            println!("Patch for proposal {}:", p.id);
            print!("{}", escape_terminal(&store.patch_text(&p)?));
            println!("{rule}");
            println!("END OF PROPOSAL {}", p.id);
            if p.flags().is_empty() {
                println!("No flags.");
            }
            for f in p.flags() {
                println!("WARNING: {}", escape_line(f));
            }
            println!("{rule}");
        }
        Review::Apply { id } => match amend::apply(ctx, &id, &now) {
            Ok(done) => {
                if let Some(b) = &done.backup {
                    println!("Backed up the files it touches to {}.", b.display());
                }
                println!(
                    "Applied {} ({} file(s)).",
                    done.proposal.id,
                    done.changes.len()
                );
            }
            Err(crgp_core::Error::Refused(msg)) => {
                println!("crgp review: {}", escape_terminal(&msg));
                return Ok(ExitCode::from(1));
            }
            Err(e) => return Err(e.into()),
        },
        Review::Reject { id } => match amend::reject(ctx, &id, &now) {
            Ok(p) => println!("Rejected {}.", p.id),
            Err(crgp_core::Error::Refused(msg)) => {
                println!("crgp review: {}", escape_terminal(&msg));
                return Ok(ExitCode::from(1));
            }
            Err(e) => return Err(e.into()),
        },
    }
    Ok(ExitCode::SUCCESS)
}
