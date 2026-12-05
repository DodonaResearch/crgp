use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use crate::config::Context;
use crate::error::Result;
use crate::model::{ContextFile, Kind, context_files, read_lossy};
use crate::text::tokens;

static LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([^\]]*)\]\(([^)\s]+)\)").expect("link pattern"));

const STOP_WORDS: &[&str] = &[
    "a", "about", "after", "all", "an", "and", "any", "are", "as", "at", "be", "before", "by",
    "can", "do", "does", "for", "from", "get", "how", "i", "in", "into", "is", "it", "its", "me",
    "my", "new", "of", "on", "one", "or", "our", "should", "so", "that", "the", "their", "then",
    "this", "to", "up", "we", "what", "when", "where", "which", "who", "why", "will", "with",
    "you", "your",
];

const WEIGHT_ROUTE: u32 = 3;
const WEIGHT_ROW: u32 = 3;
const WEIGHT_TITLE: u32 = 2;
const WEIGHT_NAME: u32 = 2;
const WEIGHT_REPO: u32 = 2;
const WEIGHT_PURPOSE: u32 = 1;

#[derive(Debug, Clone, Serialize)]
pub struct Match {
    pub path: String,
    pub score: u32,
    pub tokens: usize,
    pub title: Option<String>,
    pub row: Option<String>,
    pub matched: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RoutePlan {
    pub task: String,
    pub index: String,
    pub index_tokens: usize,
    pub matches: Vec<Match>,
    pub total_tokens: usize,
    pub budget: usize,
    pub over_budget: bool,
}

pub fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !STOP_WORDS.contains(w))
        .map(stem)
        .collect()
}

pub fn stem(word: &str) -> String {
    let len = word.chars().count();
    if len <= 3 {
        return word.to_string();
    }
    if let Some(base) = word.strip_suffix("ies") {
        return format!("{base}y");
    }
    for suffix in ["sses", "shes", "ches", "xes", "zes"] {
        if word.ends_with(suffix) {
            return word[..word.len() - 2].to_string();
        }
    }
    for suffix in ["ing", "ed"] {
        if let Some(base) = word.strip_suffix(suffix)
            && base.chars().count() >= 3
        {
            return base.to_string();
        }
    }
    if word.ends_with('s') && !["ss", "us", "is"].iter().any(|s| word.ends_with(s)) {
        return word[..word.len() - 1].to_string();
    }
    word.to_string()
}

fn routing_rows(ctx: &Context, index: &str) -> BTreeMap<String, String> {
    let mut rows: BTreeMap<String, String> = BTreeMap::new();
    let index_dir = std::path::Path::new(ctx.index())
        .parent()
        .map(crate::model::rel_string)
        .unwrap_or_default();
    for line in index.lines().filter(|l| l.starts_with('|')) {
        let first_cell = line
            .trim_matches('|')
            .split('|')
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        for cap in LINK.captures_iter(line) {
            let target = cap[2].split('#').next().unwrap_or("");
            let joined = if index_dir.is_empty() {
                target.to_string()
            } else {
                format!("{index_dir}/{target}")
            };
            let rel =
                crate::model::rel_string(&crate::check::normalise(std::path::Path::new(&joined)));
            rows.entry(rel).or_insert_with(|| first_cell.clone());
        }
    }
    rows
}

fn score(task: &BTreeSet<String>, fields: &[(u32, Vec<String>)]) -> (u32, Vec<String>) {
    let mut total = 0;
    let mut matched = Vec::new();
    for word in task {
        let best = fields
            .iter()
            .filter(|(_, ws)| ws.contains(word))
            .map(|(w, _)| *w)
            .max();
        if let Some(w) = best {
            total += w;
            matched.push(word.clone());
        }
    }
    (total, matched)
}

pub fn route(ctx: &Context, task: &str, limit: usize) -> Result<RoutePlan> {
    let index_path = ctx.root.join(ctx.index());
    let index = if index_path.is_file() {
        read_lossy(&index_path)?
    } else {
        String::new()
    };
    let index_tokens = tokens(&index, ctx.config.limits.chars_per_token);
    let rows = routing_rows(ctx, &index);
    let task_words: BTreeSet<String> = words(task).into_iter().collect();
    let candidates: Vec<ContextFile> = context_files(ctx)?
        .into_iter()
        .filter(|f| matches!(f.kind, Kind::Topic | Kind::Project | Kind::Readme))
        .collect();
    let mut matches: Vec<Match> = Vec::new();
    for file in candidates {
        let row = rows.get(&file.path).cloned();
        let name = std::path::Path::new(&file.path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let fields = vec![
            (WEIGHT_ROUTE, words(&file.routes.join(" "))),
            (WEIGHT_ROW, words(row.as_deref().unwrap_or(""))),
            (WEIGHT_TITLE, words(file.title.as_deref().unwrap_or(""))),
            (WEIGHT_NAME, words(&name)),
            (WEIGHT_REPO, words(&file.repos.join(" "))),
            (WEIGHT_PURPOSE, words(file.purpose.as_deref().unwrap_or(""))),
        ];
        let (score, matched) = score(&task_words, &fields);
        if score > 0 {
            matches.push(Match {
                path: file.path,
                score,
                tokens: file.tokens,
                title: file.title,
                row,
                matched,
            });
        }
    }
    matches.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
    matches.truncate(limit.max(1));
    let total_tokens = index_tokens + matches.iter().map(|m| m.tokens).sum::<usize>();
    let budget = ctx.config.limits.task_load_tokens;
    Ok(RoutePlan {
        task: task.to_string(),
        index: ctx.index().to_string(),
        index_tokens,
        matches,
        total_tokens,
        budget,
        over_budget: total_tokens > budget,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_drop_stop_words_and_stem() {
        assert_eq!(
            words("Deploying the new services"),
            vec!["deploy", "service"]
        );
        assert_eq!(words("DNS for a domain"), vec!["dns", "domain"]);
        assert_eq!(stem("policies"), "policy");
        assert_eq!(stem("ssh"), "ssh");
        assert_eq!(stem("boxes"), "box");
        assert_eq!(stem("deployed"), "deploy");
        assert_eq!(stem("access"), "access");
    }

    #[test]
    fn scores_take_the_best_field_per_word() {
        let task: BTreeSet<String> = ["deploy", "dns"].iter().map(|s| s.to_string()).collect();
        let fields = vec![
            (3, vec!["deploy".to_string()]),
            (1, vec!["deploy".to_string(), "dns".to_string()]),
        ];
        let (s, matched) = score(&task, &fields);
        assert_eq!(s, 4);
        assert_eq!(matched, vec!["deploy", "dns"]);
    }

    fn write(root: &std::path::Path, rel: &str, text: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn topic(title: &str, purpose: &str, routes: &str) -> String {
        format!(
            "---\ntitle: \"{title}\"\nkind: \"topic\"\npurpose: \"{purpose}\"\nroutes: {routes}\nlast_verified: \"2026-12-01\"\n---\n\n# {title}\n"
        )
    }

    fn fixture(budget: usize) -> (tempfile::TempDir, Context) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(
            root,
            "OPERATIONS.md",
            "# Index\n\n| If your task involves | Open |\n|---|---|\n| Shipping a release | [ops/deploy.md](ops/deploy.md) |\n| Name servers | [ops/dns.md](ops/dns.md) |\n",
        );
        write(
            root,
            "ops/deploy.md",
            &topic(
                "Deployment",
                "How services reach production.",
                "[\"deploy\", \"rollback\"]",
            ),
        );
        write(
            root,
            "ops/dns.md",
            &topic(
                "Domains",
                "Registrars and records for each domain.",
                "[\"DNS\", \"Cloudflare\"]",
            ),
        );
        let mut config = crate::config::Config::default();
        config.limits.task_load_tokens = budget;
        let ctx = Context::with_config(root, config).unwrap();
        (dir, ctx)
    }

    #[test]
    fn ranks_by_routes_rows_titles_and_purposes() {
        let (_dir, ctx) = fixture(10_000);
        let plan = route(&ctx, "Roll back the deployment", 3).unwrap();
        assert_eq!(plan.matches[0].path, "ops/deploy.md");
        assert_eq!(plan.matches.len(), 1);
        let plan = route(&ctx, "update the DNS records for a domain", 3).unwrap();
        assert_eq!(plan.matches[0].path, "ops/dns.md");
        assert_eq!(plan.matches[0].matched, vec!["dns", "domain", "record"]);
        let plan = route(&ctx, "shipping", 3).unwrap();
        assert_eq!(plan.matches[0].path, "ops/deploy.md");
        assert_eq!(plan.matches[0].row.as_deref(), Some("Shipping a release"));
    }

    #[test]
    fn estimates_load_and_flags_the_budget() {
        let (_dir, ctx) = fixture(10_000);
        let plan = route(&ctx, "deploy dns", 3).unwrap();
        assert_eq!(plan.matches.len(), 2);
        let expected: usize =
            plan.index_tokens + plan.matches.iter().map(|m| m.tokens).sum::<usize>();
        assert_eq!(plan.total_tokens, expected);
        assert!(!plan.over_budget);
        let (_dir, tight) = fixture(10);
        assert!(route(&tight, "deploy dns", 3).unwrap().over_budget);
    }

    #[test]
    fn unmatched_tasks_return_nothing() {
        let (_dir, ctx) = fixture(10_000);
        assert!(route(&ctx, "the of and", 3).unwrap().matches.is_empty());
    }
}
