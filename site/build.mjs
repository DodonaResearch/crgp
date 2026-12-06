import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { renderMarkdown, escapeHtml } from "./markdown.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const SITE_URL = "https://dodonaresearch.com/crgp/";
const REPO_URL = "https://github.com/DodonaResearch/crgp";
const LICENCE_URL = "https://creativecommons.org/licenses/by/4.0/";
const posix = path.posix;

function usage(message) {
  if (message) console.error("build: " + message);
  console.error("usage: node site/build.mjs --docs <dir> --spec <dir> --schema <dir> [--out <dir>]");
  process.exit(2);
}

function parseArgs(argv) {
  const args = { out: path.join(HERE, "dist") };
  for (let i = 0; i < argv.length; i++) {
    const flag = argv[i];
    const value = argv[i + 1];
    if (!["--docs", "--spec", "--schema", "--out"].includes(flag)) usage("unknown argument " + flag);
    if (value === undefined) usage("missing value for " + flag);
    args[flag.slice(2)] = path.resolve(value);
    i++;
  }
  for (const key of ["docs", "spec", "schema"]) {
    if (!args[key]) usage("--" + key + " is required");
    if (!fs.statSync(args[key], { throwIfNoEntry: false })?.isDirectory()) usage(args[key] + " is not a folder");
  }
  return args;
}

function walk(dir, prefix = "") {
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
    if (entry.name.startsWith(".")) continue;
    const rel = prefix ? prefix + "/" + entry.name : entry.name;
    if (entry.isDirectory()) out.push(...walk(path.join(dir, entry.name), rel));
    else if (entry.isFile()) out.push(rel);
  }
  return out;
}

function outPathFor(src) {
  return src.replace(/(^|\/)README\.md$/, "$1index.html").replace(/\.md$/, ".html");
}

function relativeHref(fromOut, toOut) {
  const rel = posix.relative(posix.dirname(fromOut), toOut);
  return rel === "" ? posix.basename(toOut) : rel;
}

function rootFor(out) {
  const depth = out.split("/").length - 1;
  return depth === 0 ? "" : "../".repeat(depth);
}

function fill(template, vars, name) {
  return template.replace(/\{\{(\w+)\}\}/g, (_, key) => {
    if (!(key in vars)) throw new Error("template " + name + " has no value for " + key);
    return vars[key];
  });
}

function truncate(text, limit) {
  if (text.length <= limit) return text;
  const cut = text.slice(0, limit - 1);
  const space = cut.lastIndexOf(" ");
  return (space > limit / 2 ? cut.slice(0, space) : cut).replace(/[,;:.]$/, "") + "…";
}

function readJson(file) {
  try {
    return JSON.parse(fs.readFileSync(file, "utf8"));
  } catch (error) {
    console.error("build: cannot read " + file + ": " + error.message);
    process.exit(1);
  }
}

const args = parseArgs(process.argv.slice(2));
const problems = { navWithoutPage: [], pageWithoutNav: [], links: [] };

const docsNav = readJson(path.join(args.docs, "nav.json"));
const specNav = readJson(path.join(args.spec, "nav.json"));
const version = specNav.version;
if (!version) usage("specification nav.json has no version");

const tabs = {
  docs: { key: "docs", label: "Documentation", base: "docs", dir: args.docs, nav: docsNav },
  spec: { key: "spec", label: "Specification", base: "specification", dir: args.spec, nav: specNav },
};

const pages = new Map();
const statics = new Map();

for (const tab of Object.values(tabs)) {
  for (const rel of walk(tab.dir)) {
    const src = tab.base + "/" + rel;
    if (rel === "nav.json") continue;
    if (rel.endsWith(".md")) {
      const out = outPathFor(src);
      for (const other of pages.values()) {
        if (other.out === out) usage(src + " and " + other.src + " would both become " + out);
      }
      pages.set(src, { src, out, tab, file: path.join(tab.dir, rel), inNav: false, children: [] });
    } else {
      statics.set(src, { src, out: src, file: path.join(tab.dir, rel) });
    }
  }
}
for (const rel of walk(args.schema)) {
  const src = "schema/" + rel;
  statics.set(src, { src, out: src, file: path.join(args.schema, rel) });
}

for (const tab of Object.values(tabs)) {
  const entries = [];
  const homeKey = tab.base + "/" + tab.nav.home;
  const listed = new Set();
  for (const section of tab.nav.sections) {
    for (const item of section.pages) listed.add(tab.base + "/" + item.path);
  }
  if (tab.nav.home && !listed.has(homeKey)) {
    entries.push({ key: homeKey, title: "Introduction", group: null });
  }
  for (const section of tab.nav.sections) {
    for (const item of section.pages) entries.push({ key: tab.base + "/" + item.path, title: item.title, group: section.title });
  }
  tab.entries = [];
  for (const entry of entries) {
    const page = pages.get(entry.key);
    if (!page) {
      problems.navWithoutPage.push(entry.key + " (" + entry.title + ")");
      continue;
    }
    if (page.inNav) continue;
    page.inNav = true;
    page.navTitle = entry.title;
    page.group = entry.group;
    tab.entries.push(page);
  }
  tab.home = pages.get(homeKey);
  if (!tab.home) usage("the " + tab.label.toLowerCase() + " home page " + homeKey + " does not exist");
  const orphans = [...pages.values()].filter((p) => p.tab === tab && !p.inNav);
  for (const orphan of orphans) {
    let parent = null;
    let best = -1;
    for (const candidate of tab.entries) {
      const dir = posix.dirname(candidate.src) + "/";
      if (orphan.src.startsWith(dir) && dir.length > best && candidate !== tab.home) {
        parent = candidate;
        best = dir.length;
      }
    }
    if (!parent) parent = tab.home;
    orphan.parent = parent;
    orphan.group = parent.group;
    orphan.navTitle = posix.relative(posix.dirname(parent.src), orphan.src);
    parent.children.push(orphan);
    problems.pageWithoutNav.push(orphan.src + " (shown under " + parent.navTitle + ")");
  }
  tab.order = [];
  for (const page of tab.entries) {
    tab.order.push(page);
    tab.order.push(...page.children.sort((a, b) => a.src.localeCompare(b.src)));
  }
}

for (const page of pages.values()) {
  page.source = fs.readFileSync(page.file, "utf8");
  const first = renderMarkdown(page.source, { extractTitle: true });
  page.ids = first.ids;
}

function makeResolver(page) {
  return (href) => {
    if (/^[a-z][a-z0-9+.-]*:/i.test(href) || href.startsWith("//")) return href;
    const hash = href.indexOf("#");
    const target = hash === -1 ? href : href.slice(0, hash);
    const fragment = hash === -1 ? "" : decodeURIComponent(href.slice(hash + 1));
    const report = (why) => problems.links.push(page.src + ": " + href + " (" + why + ")");
    if (href.startsWith("/")) {
      report("absolute path");
      return href;
    }
    if (target === "") {
      if (fragment && !page.ids.has(fragment)) report("no heading with this anchor");
      return "#" + fragment;
    }
    const resolved = posix.normalize(posix.join(posix.dirname(page.src), decodeURI(target)));
    let dest = pages.get(resolved) || statics.get(resolved);
    if (!dest) {
      const dir = resolved.replace(/\/$/, "");
      dest = pages.get(dir + "/README.md") || pages.get(dir + "/index.md");
    }
    if (!dest) {
      report(resolved.startsWith("..") ? "outside the published folders" : "no such page or file");
      return href;
    }
    if (fragment && !(dest.ids && dest.ids.has(fragment))) {
      report(dest.ids ? "no heading with this anchor in " + dest.src : "anchor on a file that is not a page");
    }
    return relativeHref(page.out, dest.out) + (fragment ? "#" + fragment : "");
  };
}

const layout = fs.readFileSync(path.join(HERE, "templates", "layout.html"), "utf8");
const landing = fs.readFileSync(path.join(HERE, "templates", "landing.html"), "utf8");
const stats = { diagrams: 0, code: 0, languages: new Set(), perTab: { docs: 0, spec: 0 } };
const searchIndex = [];

for (const page of pages.values()) {
  const result = renderMarkdown(page.source, { extractTitle: true, resolve: makeResolver(page) });
  page.result = result;
  page.title = result.title ? result.title.text : page.navTitle;
  stats.diagrams += result.stats.diagrams;
  stats.code += result.stats.code;
  for (const lang of result.stats.languages) stats.languages.add(lang);
  stats.perTab[page.tab.key]++;
}

function sidebarHtml(page) {
  const tab = page.tab;
  const active = page.parent || page;
  const link = (target, label) => {
    const current = target === page ? ' aria-current="page"' : "";
    return '<a href="' + escapeHtml(relativeHref(page.out, target.out)) + '"' + current + ">" + escapeHtml(label) + "</a>";
  };
  const item = (entry) => {
    let html = "<li" + (entry === active ? ' class="active"' : "") + ">" + link(entry, entry.navTitle);
    if (entry.children.length && entry === active) {
      html += '<ul class="nav-children">' + entry.children.map((child) => "<li>" + link(child, child.navTitle) + "</li>").join("") + "</ul>";
    }
    return html + "</li>";
  };
  let html = '    <nav class="sidebar" id="sidebar" aria-label="' + tab.label + '">\n      <div class="sidebar-inner">\n';
  if (tab.key === "spec") html += '        <p class="version-badge">Version <strong>' + escapeHtml(version) + "</strong></p>\n";
  const groups = [];
  for (const entry of tab.entries) {
    const last = groups[groups.length - 1];
    if (last && last.title === entry.group) last.items.push(entry);
    else groups.push({ title: entry.group, items: [entry] });
  }
  groups.forEach((group, n) => {
    const id = "nav-group-" + n;
    html += '        <div class="nav-group">\n';
    if (group.title) html += '          <p class="nav-heading" id="' + id + '">' + escapeHtml(group.title) + "</p>\n";
    html += "          <ul" + (group.title ? ' aria-labelledby="' + id + '"' : "") + ">" + group.items.map(item).join("") + "</ul>\n";
    html += "        </div>\n";
  });
  return html + "      </div>\n    </nav>";
}

function tocHtml(page) {
  const items = page.result.headings.filter((h) => h.level === 2 || h.level === 3);
  if (items.length === 0) return "";
  return (
    '    <aside class="toc" aria-labelledby="toc-title">\n      <div class="toc-inner">\n        <p class="toc-title" id="toc-title">On this page</p>\n        <ul>' +
    items.map((h) => '<li class="toc-h' + h.level + '"><a href="#' + escapeHtml(h.id) + '">' + escapeHtml(h.text) + "</a></li>").join("") +
    "</ul>\n      </div>\n    </aside>"
  );
}

function pagerHtml(page) {
  const order = page.tab.order;
  const at = order.indexOf(page);
  const prev = order[at - 1];
  const next = order[at + 1];
  const part = (target, rel, label) =>
    target
      ? '<a class="pager-' + rel + '" href="' + escapeHtml(relativeHref(page.out, target.out)) + '" rel="' + rel + '"><span>' + label + "</span><strong>" + escapeHtml(target.navTitle) + "</strong></a>"
      : '<span class="pager-' + rel + ' pager-empty"></span>';
  return '<nav class="pager" aria-label="Previous and next pages">' + part(prev, "prev", "Previous") + part(next, "next", "Next") + "</nav>";
}

function footerNote(kind) {
  const spec = "Specification version " + escapeHtml(version) + ', licensed under <a href="' + LICENCE_URL + '">CC BY 4.0</a>.';
  const code = 'The <code>crgp</code> code is licensed under <a href="' + REPO_URL + '/blob/main/LICENSE">Apache-2.0</a>.';
  const owner = "Published by Dodona Research.";
  if (kind === "spec") return spec + " " + owner;
  if (kind === "docs") return code + " " + owner;
  return spec + " " + code + " " + owner;
}

function pageShell(vars) {
  return fill(layout, { version: escapeHtml(version), ...vars }, "layout.html");
}

const outputs = new Map();

for (const page of pages.values()) {
  const tab = page.tab;
  const root = rootFor(page.out);
  const result = page.result;
  const titleHtml = result.title ? result.title.html : escapeHtml(page.title);
  const titleId = result.title ? ' id="' + result.title.id + '"' : "";
  const eyebrow = page.parent ? "Example file" : page.group || tab.label;
  const badge = tab.key === "spec" ? '<span class="badge">' + escapeHtml(version) + "</span>" : "";
  const content =
    '      <article class="doc">\n' +
    '        <header class="doc-head">\n          <p class="eyebrow">' + escapeHtml(eyebrow) + badge + "</p>\n" +
    "          <h1" + titleId + ">" + titleHtml + "</h1>\n        </header>\n" +
    '        <div class="prose">\n' + result.html + "        </div>\n        " + pagerHtml(page) + "\n      </article>";
  const toc = tocHtml(page);
  const fullTitle = page.title + (page.parent ? " (example, " + page.navTitle + ")" : "") + " | CRGP " + tab.label;
  const description = truncate(result.description || page.title + ", part of the CRGP " + tab.label.toLowerCase() + ".", 160);
  const classes = ["tab-" + tab.key];
  if (!toc) classes.push("no-toc");
  if (result.stats.diagrams) classes.push("has-diagrams");
  if (result.stats.code) classes.push("has-code");
  outputs.set(
    page.out,
    pageShell({
      root,
      title: escapeHtml(fullTitle),
      description: escapeHtml(description),
      canonical: SITE_URL + page.out.replace(/(^|\/)index\.html$/, "$1"),
      body_class: classes.join(" "),
      tab_docs: tab.key === "docs" ? ' aria-current="true"' : "",
      tab_spec: tab.key === "spec" ? ' aria-current="true"' : "",
      sidebar: sidebarHtml(page),
      content,
      toc,
      footer_note: footerNote(tab.key),
    }),
  );
  searchIndex.push({
    t: page.title,
    s: tab.label + (page.group ? " / " + page.group : ""),
    u: page.out,
    h: result.headings.filter((h) => h.level <= 3).map((h) => [h.text, h.id]),
  });
}

const docsHome = tabs.docs.home;
const quickstartMatch = docsHome.source.match(/```sh\n([\s\S]*?)\n```/);
const quickstart = renderMarkdown("```sh\n" + (quickstartMatch ? quickstartMatch[1] : "crgp check") + "\n```\n").html;
const summary =
  "CRGP is an open protocol for the context AI agents work from: the rules, facts and conventions they follow. " +
  "A context is plain Markdown in folders, with no database, hosted service or account. " +
  "A routing index sends each task to the few files it needs; in the worked example, a rollback loads an estimated 1,147 tokens against a budget of 8,000. " +
  "Every agent host reads the same files, and every change is a proposal that a person reviews and applies.";
const landingBody = fill(landing, { root: "", version: escapeHtml(version), summary: escapeHtml(summary), quickstart }, "landing.html");
outputs.set(
  "index.html",
  pageShell({
    root: "",
    title: "CRGP | Context Routing Governance Protocol",
    description: escapeHtml(truncate(summary, 160)),
    canonical: SITE_URL,
    body_class: "landing no-toc no-sidebar has-code",
    tab_docs: "",
    tab_spec: "",
    sidebar: "",
    content: '      <div class="landing-body">\n' + landingBody + "      </div>",
    toc: "",
    footer_note: footerNote("all"),
  }),
);

const specHomeHref = relativeHref("specification/index.html", tabs.spec.home.out);
outputs.set(
  "specification/index.html",
  '<!doctype html>\n<html lang="en-GB">\n<head>\n  <meta charset="utf-8">\n  <title>CRGP Specification</title>\n' +
    '  <meta name="description" content="The current version of the CRGP specification.">\n' +
    '  <meta http-equiv="refresh" content="0; url=' + specHomeHref + '">\n  <link rel="canonical" href="' + SITE_URL + tabs.spec.home.out.replace(/index\.html$/, "") + '">\n</head>\n' +
    '<body>\n  <p><a href="' + specHomeHref + '">Go to the CRGP specification, version ' + escapeHtml(version) + "</a>.</p>\n</body>\n</html>\n",
);

if (problems.navWithoutPage.length || problems.links.length) {
  console.error("build: failed");
  for (const item of problems.navWithoutPage) console.error("  nav entry without a page: " + item);
  for (const item of problems.links) console.error("  broken link: " + item);
  process.exit(1);
}

fs.rmSync(args.out, { recursive: true, force: true });
const write = (rel, data) => {
  const file = path.join(args.out, rel);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, data);
};
for (const [rel, html] of outputs) write(rel, html);
for (const item of statics.values()) write(item.out, fs.readFileSync(item.file));
for (const rel of walk(path.join(HERE, "assets"))) write("assets/" + rel, fs.readFileSync(path.join(HERE, "assets", rel)));
const indexJson = JSON.stringify(searchIndex);
write("search.json", indexJson + "\n");
write("assets/search-index.js", "window.CRGP_SEARCH = " + indexJson + ";\n");

const failures = checkOutput(args.out);
if (failures.length) {
  console.error("build: the generated site has broken links");
  for (const failure of failures) console.error("  " + failure);
  process.exit(1);
}

const fileCount = walk(args.out).length;
console.log("build: wrote " + fileCount + " files to " + args.out);
console.log("  documentation pages: " + stats.perTab.docs + " (" + tabs.docs.entries.length + " in nav)");
console.log("  specification pages: " + stats.perTab.spec + " (" + tabs.spec.entries.length + " in nav)");
console.log("  diagrams: " + stats.diagrams + ", code blocks: " + stats.code + " (" + [...stats.languages].sort().join(", ") + ")");
for (const item of problems.pageWithoutNav) console.log("  page not in nav: " + item);

function checkOutput(dir) {
  const files = walk(dir).filter((f) => f.endsWith(".html"));
  const idCache = new Map();
  const idsOf = (rel) => {
    if (!idCache.has(rel)) {
      const html = fs.readFileSync(path.join(dir, rel), "utf8");
      idCache.set(rel, new Set([...html.matchAll(/\sid="([^"]*)"/g)].map((m) => m[1])));
    }
    return idCache.get(rel);
  };
  const found = [];
  for (const rel of files) {
    const html = fs.readFileSync(path.join(dir, rel), "utf8");
    for (const m of html.matchAll(/\s(?:href|src)="([^"]*)"/g)) {
      const raw = m[1].replace(/&amp;/g, "&");
      if (/^[a-z][a-z0-9+.-]*:/i.test(raw) || raw.startsWith("//")) continue;
      if (raw.startsWith("/")) {
        found.push(rel + ": absolute link " + raw);
        continue;
      }
      const hash = raw.indexOf("#");
      const target = hash === -1 ? raw : raw.slice(0, hash);
      const fragment = hash === -1 ? "" : decodeURIComponent(raw.slice(hash + 1));
      let dest = target === "" ? rel : posix.normalize(posix.join(posix.dirname(rel), decodeURI(target)));
      if (dest.endsWith("/") || dest === ".") dest = posix.join(dest, "index.html");
      if (dest.startsWith("..") || !fs.existsSync(path.join(dir, dest)) || fs.statSync(path.join(dir, dest)).isDirectory()) {
        found.push(rel + ": " + raw + " (missing)");
        continue;
      }
      if (fragment && dest.endsWith(".html") && !idsOf(dest).has(fragment)) found.push(rel + ": " + raw + " (no such anchor)");
    }
  }
  return found;
}
