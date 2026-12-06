const ESCAPES = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };

export function escapeHtml(text) {
  return String(text).replace(/[&<>"']/g, (c) => ESCAPES[c]);
}

const ENTITY_DECODE = { "&amp;": "&", "&lt;": "<", "&gt;": ">", "&quot;": '"', "&#39;": "'" };

export function htmlToText(html) {
  return html
    .replace(/<[^>]*>/g, "")
    .replace(/&(?:amp|lt|gt|quot|#39);/g, (e) => ENTITY_DECODE[e]);
}

export function slugify(text) {
  return text
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{M}\p{N}\p{Pc} -]/gu, "")
    .replace(/ /g, "-");
}

const FENCE_OPEN = /^( {0,3})(`{3,}|~{3,})(.*)$/;
const HEADING = /^ {0,3}(#{1,6})(?:[ \t]+(.*?))?(?:[ \t]+#+)?[ \t]*$/;
const RULE = /^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/;
const QUOTE = /^ {0,3}> ?/;
const LIST_ITEM = /^( {0,3})([-*+]|\d{1,9}[.)])([ \t]+|$)/;
const TABLE_SEPARATOR = /^[ \t]*\|?[ \t]*:?-+:?[ \t]*(\|[ \t]*:?-+:?[ \t]*)*\|?[ \t]*$/;

const isBlank = (line) => /^[ \t]*$/.test(line);
const indentOf = (line) => line.match(/^ */)[0].length;

function expandTabs(line) {
  if (!line.includes("\t")) return line;
  let out = "";
  for (const ch of line) {
    if (ch === "\t") out += " ".repeat(4 - (out.length % 4));
    else out += ch;
  }
  return out;
}

function splitRow(line) {
  let row = line.trim();
  if (row.startsWith("|")) row = row.slice(1);
  if (row.endsWith("|") && !row.endsWith("\\|")) row = row.slice(0, -1);
  const cells = [];
  let current = "";
  for (let i = 0; i < row.length; i++) {
    const ch = row[i];
    if (ch === "\\" && row[i + 1] === "|") {
      current += "|";
      i++;
    } else if (ch === "|") {
      cells.push(current.trim());
      current = "";
    } else {
      current += ch;
    }
  }
  cells.push(current.trim());
  return cells;
}

function startsTable(lines, i) {
  if (i + 1 >= lines.length || !lines[i].includes("|")) return false;
  if (!TABLE_SEPARATOR.test(lines[i + 1]) || !lines[i + 1].includes("-")) return false;
  const header = splitRow(lines[i]);
  const separator = splitRow(lines[i + 1]);
  return header.length === separator.length && (header.length > 1 || lines[i + 1].includes("|"));
}

function interruptsParagraph(line) {
  const fence = line.match(FENCE_OPEN);
  if (fence && !(fence[2][0] === "`" && fence[3].includes("`"))) return true;
  if (HEADING.test(line) || RULE.test(line) || QUOTE.test(line)) return true;
  const m = line.match(LIST_ITEM);
  if (m && m[3] !== "" && (!/\d/.test(m[2]) || parseInt(m[2], 10) === 1)) return true;
  return false;
}

function parseBlocks(lines) {
  const blocks = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (isBlank(line)) {
      i++;
      continue;
    }
    let m = line.match(FENCE_OPEN);
    if (m && !(m[2][0] === "`" && m[3].includes("`"))) {
      const indent = m[1].length;
      const fence = m[2];
      const info = m[3].trim();
      const close = new RegExp("^ {0,3}" + (fence[0] === "`" ? "`" : "~") + "{" + fence.length + ",}[ \\t]*$");
      const body = [];
      i++;
      while (i < lines.length && !close.test(lines[i])) {
        const l = lines[i];
        body.push(l.slice(Math.min(indent, indentOf(l))));
        i++;
      }
      i++;
      blocks.push({ type: "code", lang: info.split(/\s+/)[0] || "", text: body.join("\n") });
      continue;
    }
    m = line.match(HEADING);
    if (m) {
      blocks.push({ type: "heading", level: m[1].length, text: (m[2] || "").trim() });
      i++;
      continue;
    }
    if (RULE.test(line)) {
      blocks.push({ type: "rule" });
      i++;
      continue;
    }
    if (QUOTE.test(line)) {
      const inner = [];
      while (i < lines.length && !isBlank(lines[i])) {
        if (QUOTE.test(lines[i])) inner.push(lines[i].replace(QUOTE, ""));
        else if (inner.length && !interruptsParagraph(lines[i])) inner.push(lines[i]);
        else break;
        i++;
      }
      blocks.push({ type: "quote", children: parseBlocks(inner) });
      continue;
    }
    if (LIST_ITEM.test(line)) {
      const result = parseList(lines, i);
      blocks.push(result.block);
      i = result.next;
      continue;
    }
    if (startsTable(lines, i)) {
      const header = splitRow(lines[i]);
      const align = splitRow(lines[i + 1]).map((cell) => {
        const left = cell.startsWith(":");
        const right = cell.endsWith(":");
        return left && right ? "center" : right ? "right" : left ? "left" : "";
      });
      const rows = [];
      i += 2;
      while (i < lines.length && !isBlank(lines[i]) && lines[i].includes("|") && !interruptsParagraph(lines[i])) {
        const cells = splitRow(lines[i]);
        while (cells.length < header.length) cells.push("");
        rows.push(cells.slice(0, header.length));
        i++;
      }
      blocks.push({ type: "table", header, align, rows });
      continue;
    }
    const para = [];
    while (i < lines.length && !isBlank(lines[i])) {
      if (para.length && (interruptsParagraph(lines[i]) || startsTable(lines, i))) break;
      para.push(lines[i].replace(/^[ \t]+/, ""));
      i++;
    }
    blocks.push({ type: "paragraph", text: para.join("\n").replace(/[ \t]+$/, "") });
  }
  return blocks;
}

function hasTopLevelBlank(lines) {
  let fence = null;
  let seenContent = false;
  let pendingBlank = false;
  for (const line of lines) {
    const m = line.match(FENCE_OPEN);
    if (fence) {
      if (new RegExp("^ {0,3}" + fence[0] + "{" + fence.length + ",}[ \\t]*$").test(line)) fence = null;
      continue;
    }
    if (m) fence = m[2];
    if (isBlank(line)) {
      if (seenContent) pendingBlank = true;
      continue;
    }
    if (pendingBlank && indentOf(line) === 0) return true;
    pendingBlank = false;
    seenContent = true;
  }
  return false;
}

function parseList(lines, i) {
  const first = lines[i].match(LIST_ITEM);
  const ordered = /\d/.test(first[2]);
  const marker = first[2].slice(-1);
  const start = ordered ? parseInt(first[2], 10) : 1;
  const items = [];
  let loose = false;
  while (i < lines.length) {
    const m = lines[i].match(LIST_ITEM);
    if (!m) break;
    if (/\d/.test(m[2]) !== ordered || m[2].slice(-1) !== marker) break;
    const markerEnd = m[1].length + m[2].length;
    const gap = m[3].length;
    const contentCol = gap === 0 ? markerEnd + 1 : gap > 4 ? markerEnd + 1 : markerEnd + gap;
    const itemLines = [lines[i].slice(Math.min(contentCol, lines[i].length))];
    if (gap > 4) itemLines[0] = lines[i].slice(markerEnd + 1);
    i++;
    let sawBlank = false;
    while (i < lines.length) {
      const l = lines[i];
      if (isBlank(l)) {
        itemLines.push("");
        sawBlank = true;
        i++;
        continue;
      }
      if (indentOf(l) >= contentCol) {
        itemLines.push(l.slice(contentCol));
        sawBlank = false;
        i++;
        continue;
      }
      if (sawBlank || LIST_ITEM.test(l) || interruptsParagraph(l)) break;
      itemLines.push(l.replace(/^ +/, ""));
      i++;
    }
    let trailing = 0;
    while (itemLines.length && isBlank(itemLines[itemLines.length - 1])) {
      itemLines.pop();
      trailing++;
    }
    if (hasTopLevelBlank(itemLines)) loose = true;
    items.push(parseBlocks(itemLines));
    if (trailing > 0 && i < lines.length) {
      const next = lines[i].match(LIST_ITEM);
      if (next && /\d/.test(next[2]) === ordered && next[2].slice(-1) === marker) loose = true;
    }
    if (trailing > 0 && (i >= lines.length || !LIST_ITEM.test(lines[i]))) break;
  }
  return { block: { type: "list", ordered, start, loose, items }, next: i };
}

const PUNCT = /[\p{P}\p{S}]/u;
const SPACE = /\s/u;
const ESCAPABLE = /[!-/:-@[-`{-~]/;

function findCodeSpanEnd(src, i, n) {
  let j = i + n;
  while (j < src.length) {
    if (src[j] === "`") {
      let k = j;
      while (k < src.length && src[k] === "`") k++;
      if (k - j === n) return j;
      j = k;
    } else {
      j++;
    }
  }
  return -1;
}

function parseLinkAt(src, i) {
  let depth = 0;
  let j = i + 1;
  let close = -1;
  while (j < src.length) {
    const ch = src[j];
    if (ch === "\\") {
      j += 2;
      continue;
    }
    if (ch === "`") {
      let k = j;
      while (k < src.length && src[k] === "`") k++;
      const end = findCodeSpanEnd(src, j, k - j);
      j = end === -1 ? k : end + (k - j);
      continue;
    }
    if (ch === "[") depth++;
    else if (ch === "]") {
      if (depth === 0) {
        close = j;
        break;
      }
      depth--;
    }
    j++;
  }
  if (close === -1 || src[close + 1] !== "(") return null;
  let k = close + 2;
  while (k < src.length && /[ \t\n]/.test(src[k])) k++;
  let href = "";
  if (src[k] === "<") {
    const end = src.indexOf(">", k);
    if (end === -1) return null;
    href = src.slice(k + 1, end);
    k = end + 1;
  } else {
    let parens = 0;
    const startHref = k;
    while (k < src.length) {
      const ch = src[k];
      if (ch === "\\" && ESCAPABLE.test(src[k + 1] || "")) {
        k += 2;
        continue;
      }
      if (/\s/.test(ch)) break;
      if (ch === "(") parens++;
      if (ch === ")") {
        if (parens === 0) break;
        parens--;
      }
      k++;
    }
    href = src.slice(startHref, k).replace(/\\([!-/:-@[-`{-~])/g, "$1");
  }
  while (k < src.length && /[ \t\n]/.test(src[k])) k++;
  let title = null;
  if (src[k] === '"' || src[k] === "'") {
    const quote = src[k];
    const end = src.indexOf(quote, k + 1);
    if (end === -1) return null;
    title = src.slice(k + 1, end);
    k = end + 1;
    while (k < src.length && /[ \t\n]/.test(src[k])) k++;
  }
  if (src[k] !== ")") return null;
  return { text: src.slice(i + 1, close), href, title, end: k + 1 };
}

function flanking(src, start, end) {
  const before = start > 0 ? src[start - 1] : " ";
  const after = end < src.length ? src[end] : " ";
  const bs = SPACE.test(before);
  const as = SPACE.test(after);
  const bp = PUNCT.test(before);
  const ap = PUNCT.test(after);
  const left = !as && (!ap || bs || bp);
  const right = !bs && (!bp || as || ap);
  return { left, right, bp, ap };
}

function processEmphasis(nodes) {
  for (let ci = 0; ci < nodes.length; ci++) {
    const closer = nodes[ci];
    if (closer.t !== "delim" || !closer.close || closer.n === 0) continue;
    for (let oi = ci - 1; oi >= 0; oi--) {
      const opener = nodes[oi];
      if (opener.t !== "delim" || opener.ch !== closer.ch || !opener.open || opener.n === 0) continue;
      if ((opener.close || closer.open) && (opener.origN + closer.origN) % 3 === 0 && !(opener.origN % 3 === 0 && closer.origN % 3 === 0)) continue;
      const use = opener.n >= 2 && closer.n >= 2 ? 2 : 1;
      opener.n -= use;
      closer.n -= use;
      const tag = use === 2 ? "strong" : "em";
      for (let k = oi + 1; k < ci; k++) {
        if (nodes[k].t === "delim") nodes[k] = { t: "text", v: nodes[k].ch.repeat(nodes[k].n) };
      }
      nodes.splice(ci, 0, { t: "html", v: "</" + tag + ">" });
      nodes.splice(oi + 1, 0, { t: "html", v: "<" + tag + ">" });
      ci += closer.n > 0 ? 1 : 2;
      break;
    }
  }
}

export function renderInline(src, ctx) {
  const nodes = [];
  let buf = "";
  const flush = () => {
    if (buf) nodes.push({ t: "text", v: buf });
    buf = "";
  };
  let i = 0;
  while (i < src.length) {
    const ch = src[i];
    if (ch === "\\") {
      const next = src[i + 1];
      if (next === "\n") {
        flush();
        nodes.push({ t: "html", v: "<br>\n" });
        i += 2;
        continue;
      }
      if (next !== undefined && ESCAPABLE.test(next)) {
        buf += next;
        i += 2;
        continue;
      }
    }
    if (ch === "`") {
      let k = i;
      while (k < src.length && src[k] === "`") k++;
      const n = k - i;
      const end = findCodeSpanEnd(src, i, n);
      if (end === -1) {
        buf += src.slice(i, k);
        i = k;
        continue;
      }
      let code = src.slice(k, end).replace(/\n/g, " ");
      if (code.length > 1 && code.startsWith(" ") && code.endsWith(" ") && code.trim() !== "") code = code.slice(1, -1);
      flush();
      nodes.push({ t: "html", v: "<code>" + escapeHtml(code) + "</code>" });
      i = end + n;
      continue;
    }
    if ((ch === "[" || (ch === "!" && src[i + 1] === "[")) && !ctx.noLinks) {
      const image = ch === "!";
      const link = parseLinkAt(src, image ? i + 1 : i);
      if (link) {
        flush();
        const href = ctx.resolve ? ctx.resolve(link.href) : link.href;
        const title = link.title ? ' title="' + escapeHtml(link.title) + '"' : "";
        if (image) {
          nodes.push({ t: "html", v: '<img src="' + escapeHtml(href) + '" alt="' + escapeHtml(htmlToText(renderInline(link.text, { ...ctx, noLinks: true }))) + '"' + title + ">" });
        } else {
          const external = /^[a-z][a-z0-9+.-]*:/i.test(href) ? ' rel="noopener"' : "";
          nodes.push({ t: "html", v: '<a href="' + escapeHtml(href) + '"' + title + external + ">" + renderInline(link.text, { ...ctx, noLinks: true }) + "</a>" });
        }
        i = link.end;
        continue;
      }
    }
    if (ch === "<") {
      const m = src.slice(i).match(/^<((?:https?:\/\/|mailto:)[^\s<>]+)>/);
      if (m) {
        flush();
        const label = m[1].replace(/^mailto:/, "");
        nodes.push({ t: "html", v: '<a href="' + escapeHtml(m[1]) + '" rel="noopener">' + escapeHtml(label) + "</a>" });
        i += m[0].length;
        continue;
      }
    }
    if (ch === "h" && !ctx.noLinks && (i === 0 || /[\s(]/.test(src[i - 1]))) {
      const m = src.slice(i).match(/^https?:\/\/[^\s<>]*[^\s<>.,:;"')\]*_]/);
      if (m) {
        flush();
        nodes.push({ t: "html", v: '<a href="' + escapeHtml(m[0]) + '" rel="noopener">' + escapeHtml(m[0]) + "</a>" });
        i += m[0].length;
        continue;
      }
    }
    if (ch === "*" || ch === "_") {
      let k = i;
      while (k < src.length && src[k] === ch) k++;
      const f = flanking(src, i, k);
      let open;
      let close;
      if (ch === "*") {
        open = f.left;
        close = f.right;
      } else {
        open = f.left && (!f.right || f.bp);
        close = f.right && (!f.left || f.ap);
      }
      flush();
      nodes.push({ t: "delim", ch, n: k - i, origN: k - i, open, close });
      i = k;
      continue;
    }
    if (ch === "\n") {
      const hard = / {2,}$/.test(buf);
      buf = buf.replace(/ +$/, "");
      if (hard) {
        flush();
        nodes.push({ t: "html", v: "<br>\n" });
      } else {
        buf += "\n";
      }
      i++;
      continue;
    }
    buf += ch;
    i++;
  }
  flush();
  processEmphasis(nodes);
  return nodes
    .map((n) => (n.t === "text" ? escapeHtml(n.v) : n.t === "delim" ? escapeHtml(n.ch.repeat(n.n)) : n.v))
    .join("");
}

function splitFrontmatter(src) {
  const m = src.match(/^---[ \t]*\n([\s\S]*?)\n---[ \t]*(?:\n|$)/);
  if (!m) return { frontmatter: null, body: src };
  return { frontmatter: m[1], body: src.slice(m[0].length) };
}

export function renderMarkdown(source, options = {}) {
  const ctx = { resolve: options.resolve };
  const normalised = source.replace(/\r\n?/g, "\n").replace(/^﻿/, "");
  const { frontmatter, body } = splitFrontmatter(normalised);
  const lines = body.split("\n").map(expandTabs);
  const blocks = parseBlocks(lines);
  const headings = [];
  const used = new Map();
  const stats = { code: 0, diagrams: 0, languages: new Set() };
  let title = null;
  let description = "";

  const uniqueId = (base) => {
    const root = base || "section";
    let id = root;
    if (used.has(id)) {
      let n = used.get(root);
      do {
        n++;
        id = root + "-" + n;
      } while (used.has(id));
      used.set(root, n);
    }
    used.set(id, 0);
    return id;
  };

  const codeBlock = (lang, text) => {
    if (lang === "mermaid") {
      stats.diagrams++;
      return '<figure class="diagram"><pre class="mermaid-src">' + escapeHtml(text) + "</pre></figure>\n";
    }
    stats.code++;
    if (lang) stats.languages.add(lang);
    const cls = lang ? ' class="language-' + escapeHtml(lang) + '"' : ' class="nohighlight"';
    const label = lang ? '<span class="code-lang">' + escapeHtml(lang) + "</span>" : '<span class="code-lang"></span>';
    return (
      '<div class="code">' +
      '<div class="code-head">' + label + '<button type="button" class="copy" aria-label="Copy code to clipboard">Copy</button></div>' +
      "<pre><code" + cls + ">" + escapeHtml(text) + "</code></pre></div>\n"
    );
  };

  const render = (list, tight) => {
    let html = "";
    for (const block of list) {
      switch (block.type) {
        case "heading": {
          const inner = renderInline(block.text, ctx);
          const text = htmlToText(inner).trim();
          const id = uniqueId(slugify(text));
          if (block.level === 1 && title === null && options.extractTitle) {
            title = { text, html: inner, id };
            break;
          }
          headings.push({ level: block.level, text, id });
          html += "<h" + block.level + ' id="' + id + '">' + inner + '<a class="anchor" href="#' + id + '" aria-label="Link to this section"></a></h' + block.level + ">\n";
          break;
        }
        case "paragraph": {
          const inner = renderInline(block.text, ctx);
          if (!description) {
            const text = htmlToText(inner).replace(/\s+/g, " ").trim();
            if (text.length >= 60) description = text;
          }
          html += tight ? inner + "\n" : "<p>" + inner + "</p>\n";
          break;
        }
        case "code":
          html += codeBlock(block.lang, block.text);
          break;
        case "rule":
          html += "<hr>\n";
          break;
        case "quote":
          html += "<blockquote>\n" + render(block.children, false) + "</blockquote>\n";
          break;
        case "list": {
          const tag = block.ordered ? "ol" : "ul";
          const start = block.ordered && block.start !== 1 ? ' start="' + block.start + '"' : "";
          html += "<" + tag + start + ">\n";
          for (const item of block.items) {
            html += "<li>" + render(item, !block.loose).replace(/\n$/, "") + "</li>\n";
          }
          html += "</" + tag + ">\n";
          break;
        }
        case "table": {
          const cellAlign = (j) => (block.align[j] ? ' style="text-align:' + block.align[j] + '"' : "");
          html += '<div class="table-wrap"><table>\n<thead><tr>';
          block.header.forEach((cell, j) => {
            html += "<th" + cellAlign(j) + ">" + renderInline(cell, ctx) + "</th>";
          });
          html += "</tr></thead>\n<tbody>\n";
          for (const row of block.rows) {
            html += "<tr>";
            row.forEach((cell, j) => {
              html += "<td" + cellAlign(j) + ">" + renderInline(cell, ctx) + "</td>";
            });
            html += "</tr>\n";
          }
          html += "</tbody></table></div>\n";
          break;
        }
        default:
          break;
      }
    }
    return html;
  };

  let html = "";
  if (frontmatter !== null) {
    html += '<p class="frontmatter-label">Frontmatter</p>\n' + codeBlock("yaml", frontmatter);
  }
  html += render(blocks, false);
  const ids = new Set(headings.map((h) => h.id));
  if (title) ids.add(title.id);
  return { html, title, headings, ids, description, frontmatter, stats };
}
