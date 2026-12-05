use jiff::ZonedDateTime as Zoned;
use serde::Serialize;

use crate::amend::{Status, Store, is_stalled};
use crate::check::{Measures, check};
use crate::config::{Context, Limits};
use crate::error::Result;
use crate::text::thousands;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Health {
    Ok,
    Over,
    Info,
}

impl Health {
    pub fn as_str(self) -> &'static str {
        match self {
            Health::Ok => "ok",
            Health::Over => "over",
            Health::Info => "info",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Row {
    pub measure: String,
    pub value: String,
    pub limit: String,
    pub status: Health,
}

#[derive(Debug, Clone, Serialize)]
pub struct Amendment {
    pub proposals_waiting: usize,
    pub proposals_stalled: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Audit {
    pub date: String,
    pub measures: Measures,
    pub amendment: Amendment,
    pub limits: Limits,
    pub errors: usize,
    pub warnings: usize,
    pub rows: Vec<Row>,
}

fn health(over: bool) -> Health {
    if over { Health::Over } else { Health::Ok }
}

pub fn audit(ctx: &Context, now: &Zoned) -> Result<Audit> {
    let report = check(ctx, now.date())?;
    let m = &report.measures;
    let l = &report.limits;
    let proposals = Store::new(ctx).list()?;
    let waiting = proposals
        .iter()
        .filter(|p| p.status == Status::Proposed)
        .count();
    let stalled = proposals.iter().filter(|p| is_stalled(ctx, p, now)).count();
    let route = m
        .task_load_max_route
        .as_deref()
        .map(|r| format!(" ({r})"))
        .unwrap_or_default();
    let rows = vec![
        Row {
            measure: "Index size (lines)".into(),
            value: thousands(m.index_lines),
            limit: thousands(l.index_lines),
            status: health(m.index_lines > l.index_lines),
        },
        Row {
            measure: "Index load (tokens)".into(),
            value: thousands(m.index_tokens),
            limit: String::new(),
            status: Health::Info,
        },
        Row {
            measure: "Task load, largest (tokens)".into(),
            value: format!("{}{route}", thousands(m.task_load_max_tokens)),
            limit: thousands(l.task_load_tokens),
            status: health(m.task_load_max_tokens > l.task_load_tokens),
        },
        Row {
            measure: "Routes over the load budget".into(),
            value: thousands(m.routes_over_budget),
            limit: "0".into(),
            status: health(m.routes_over_budget > 0),
        },
        Row {
            measure: "Freshness: stale standing files".into(),
            value: format!("{} of {}", m.stale_files, m.standing_files),
            limit: format!("{} days", l.freshness_days),
            status: health(m.stale_files > 0),
        },
        Row {
            measure: "Files (with frontmatter)".into(),
            value: format!("{} ({})", m.files, m.files_with_frontmatter),
            limit: String::new(),
            status: Health::Info,
        },
        Row {
            measure: "Amendment flow: waiting proposals".into(),
            value: waiting.to_string(),
            limit: "1".into(),
            status: health(waiting > 1),
        },
        Row {
            measure: "Amendment flow: stalled proposals".into(),
            value: stalled.to_string(),
            limit: format!("{} days", l.stall_days),
            status: health(stalled > 0),
        },
        Row {
            measure: "Check errors".into(),
            value: report.errors.len().to_string(),
            limit: "0".into(),
            status: health(!report.errors.is_empty()),
        },
    ];
    Ok(Audit {
        date: now.date().to_string(),
        measures: report.measures.clone(),
        amendment: Amendment {
            proposals_waiting: waiting,
            proposals_stalled: stalled,
        },
        limits: report.limits.clone(),
        errors: report.errors.len(),
        warnings: report.warnings.len(),
        rows,
    })
}
