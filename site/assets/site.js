(function () {
  "use strict";

  var CDN = {
    mermaid: {
      src: "https://cdn.jsdelivr.net/npm/mermaid@11.4.1/dist/mermaid.min.js",
      integrity: "sha384-rbtjAdnIQE/aQJGEgXrVUlMibdfTSa4PQju4HDhN3sR2PmaKFzhEafuePsl9H/9I"
    },
    highlight: {
      src: "https://cdn.jsdelivr.net/npm/@highlightjs/cdn-assets@11.10.0/highlight.min.js",
      integrity: "sha384-GdEWAbCjn+ghjX0gLx7/N1hyTVmPAjdC2OvoAA0RyNcAOhqwtT8qnbCxWle2+uJX"
    },
    abnf: {
      src: "https://cdn.jsdelivr.net/npm/@highlightjs/cdn-assets@11.10.0/languages/abnf.min.js",
      integrity: "sha384-AUNDJl44vrpeLXyYqx/XsT+1pMNhWBAImuI7Vq7AaWEbiAlfsD+c2eeP5MevsDBK"
    }
  };

  var root = document.documentElement;
  var body = document.body;
  var siteRoot = body.getAttribute("data-root") || "";
  var darkQuery = window.matchMedia ? window.matchMedia("(prefers-color-scheme: dark)") : null;

  function loadScript(entry) {
    return new Promise(function (resolve, reject) {
      var script = document.createElement("script");
      script.src = entry.src;
      if (entry.integrity) {
        script.integrity = entry.integrity;
        script.crossOrigin = "anonymous";
      }
      script.onload = resolve;
      script.onerror = function () { reject(new Error("Could not load " + entry.src)); };
      document.head.appendChild(script);
    });
  }

  function currentTheme() {
    var chosen = root.getAttribute("data-theme");
    if (chosen === "light" || chosen === "dark") return chosen;
    return darkQuery && darkQuery.matches ? "dark" : "light";
  }

  var themeButton = document.querySelector(".theme-button");
  var themeListeners = [];

  function syncThemeButton() {
    if (!themeButton) return;
    var next = currentTheme() === "dark" ? "light" : "dark";
    themeButton.setAttribute("aria-label", "Switch to " + next + " theme");
    themeButton.setAttribute("title", "Switch to " + next + " theme");
  }

  function themeChanged() {
    syncThemeButton();
    themeListeners.forEach(function (fn) { fn(currentTheme()); });
  }

  if (themeButton) {
    themeButton.addEventListener("click", function () {
      var next = currentTheme() === "dark" ? "light" : "dark";
      root.setAttribute("data-theme", next);
      try { localStorage.setItem("crgp-theme", next); } catch (e) {}
      themeChanged();
    });
  }
  if (darkQuery && darkQuery.addEventListener) {
    darkQuery.addEventListener("change", function () {
      if (!root.getAttribute("data-theme")) themeChanged();
    });
  }
  syncThemeButton();

  var menuButton = document.querySelector(".menu-button");
  var sidebar = document.getElementById("sidebar");
  var scrim = document.querySelector(".scrim");

  function setMenu(open, restoreFocus) {
    if (!sidebar || !menuButton) return;
    body.classList.toggle("nav-open", open);
    menuButton.setAttribute("aria-expanded", open ? "true" : "false");
    menuButton.setAttribute("aria-label", open ? "Close navigation" : "Open navigation");
    if (scrim) scrim.hidden = !open;
    if (open) {
      var target = sidebar.querySelector('[aria-current="page"]') || sidebar.querySelector("a");
      if (target) target.focus();
    } else if (restoreFocus) {
      menuButton.focus();
    }
  }

  if (menuButton && sidebar) {
    menuButton.addEventListener("click", function () {
      setMenu(!body.classList.contains("nav-open"), false);
    });
    if (scrim) scrim.addEventListener("click", function () { setMenu(false, true); });
    sidebar.addEventListener("keydown", function (event) {
      if (event.key === "Escape" && body.classList.contains("nav-open")) setMenu(false, true);
    });
    window.addEventListener("resize", function () {
      if (window.innerWidth > 860 && body.classList.contains("nav-open")) setMenu(false, false);
    });
    var current = sidebar.querySelector('[aria-current="page"]');
    if (current && current.scrollIntoView) {
      var box = current.getBoundingClientRect();
      var area = sidebar.getBoundingClientRect();
      if (box.bottom > area.bottom - 40) sidebar.scrollTop = current.offsetTop - area.height / 3;
    }
  }

  function copyText(text) {
    if (navigator.clipboard && window.isSecureContext) return navigator.clipboard.writeText(text);
    return new Promise(function (resolve, reject) {
      var area = document.createElement("textarea");
      area.value = text;
      area.setAttribute("readonly", "");
      area.style.position = "fixed";
      area.style.opacity = "0";
      document.body.appendChild(area);
      area.select();
      var ok = false;
      try { ok = document.execCommand("copy"); } catch (e) { ok = false; }
      document.body.removeChild(area);
      if (ok) resolve(); else reject(new Error("Copy failed"));
    });
  }

  document.addEventListener("click", function (event) {
    var button = event.target.closest ? event.target.closest(".copy") : null;
    if (!button) return;
    var block = button.closest(".code");
    var code = block ? block.querySelector("pre code") : null;
    if (!code) return;
    copyText(code.textContent).then(function () {
      button.textContent = "Copied";
      button.classList.add("copied");
    }, function () {
      button.textContent = "Press Ctrl+C";
      var range = document.createRange();
      range.selectNodeContents(code);
      var selection = window.getSelection();
      selection.removeAllRanges();
      selection.addRange(range);
    });
    setTimeout(function () {
      button.textContent = "Copy";
      button.classList.remove("copied");
    }, 1800);
  });

  var codeBlocks = document.querySelectorAll('pre code[class*="language-"]');
  if (codeBlocks.length) {
    loadScript(CDN.highlight).then(function () {
      var needsAbnf = document.querySelector("code.language-abnf");
      return needsAbnf ? loadScript(CDN.abnf).catch(function () {}) : null;
    }).then(function () {
      if (!window.hljs) return;
      Array.prototype.forEach.call(codeBlocks, function (block) {
        var lang = block.className.replace("language-", "").split(" ")[0];
        if (window.hljs.getLanguage(lang)) window.hljs.highlightElement(block);
      });
    }).catch(function () {});
  }

  var diagrams = Array.prototype.slice.call(document.querySelectorAll(".diagram"));
  if (diagrams.length) {
    var sources = diagrams.map(function (figure) {
      var pre = figure.querySelector(".mermaid-src");
      return pre ? pre.textContent : "";
    });
    var renderCount = 0;

    var palettes = {
      light: {
        background: "#ffffff",
        primaryColor: "#f6f6f4",
        primaryBorderColor: "#4a4a4a",
        primaryTextColor: "#111111",
        secondaryColor: "#ecebe6",
        secondaryBorderColor: "#4a4a4a",
        secondaryTextColor: "#111111",
        tertiaryColor: "#fbfbfa",
        tertiaryBorderColor: "#9a9a96",
        tertiaryTextColor: "#111111",
        lineColor: "#4a4a4a",
        textColor: "#111111",
        mainBkg: "#f6f6f4",
        nodeBorder: "#4a4a4a",
        clusterBkg: "#fbfbfa",
        clusterBorder: "#9a9a96",
        edgeLabelBackground: "#ffffff",
        titleColor: "#111111",
        actorBkg: "#f6f6f4",
        actorBorder: "#4a4a4a",
        actorTextColor: "#111111",
        actorLineColor: "#9a9a96",
        signalColor: "#333333",
        signalTextColor: "#111111",
        labelBoxBkgColor: "#f6f6f4",
        labelBoxBorderColor: "#4a4a4a",
        labelTextColor: "#111111",
        loopTextColor: "#111111",
        noteBkgColor: "#fbf5df",
        noteBorderColor: "#a89b6a",
        noteTextColor: "#111111",
        activationBkgColor: "#ecebe6",
        activationBorderColor: "#4a4a4a",
        sequenceNumberColor: "#ffffff"
      },
      dark: {
        background: "#121212",
        primaryColor: "#222220",
        primaryBorderColor: "#b8b7b2",
        primaryTextColor: "#ecebe8",
        secondaryColor: "#2c2c2a",
        secondaryBorderColor: "#b8b7b2",
        secondaryTextColor: "#ecebe8",
        tertiaryColor: "#191918",
        tertiaryBorderColor: "#5a5a57",
        tertiaryTextColor: "#ecebe8",
        lineColor: "#b8b7b2",
        textColor: "#ecebe8",
        mainBkg: "#222220",
        nodeBorder: "#b8b7b2",
        clusterBkg: "#191918",
        clusterBorder: "#5a5a57",
        edgeLabelBackground: "#121212",
        titleColor: "#ecebe8",
        actorBkg: "#222220",
        actorBorder: "#b8b7b2",
        actorTextColor: "#ecebe8",
        actorLineColor: "#6e6e6a",
        signalColor: "#d6d5d0",
        signalTextColor: "#ecebe8",
        labelBoxBkgColor: "#222220",
        labelBoxBorderColor: "#b8b7b2",
        labelTextColor: "#ecebe8",
        loopTextColor: "#ecebe8",
        noteBkgColor: "#3a3420",
        noteBorderColor: "#8c7f52",
        noteTextColor: "#ecebe8",
        activationBkgColor: "#2c2c2a",
        activationBorderColor: "#b8b7b2",
        sequenceNumberColor: "#121212"
      }
    };

    var renderAll = function (theme) {
      var mermaid = window.mermaid;
      if (!mermaid) return Promise.resolve();
      var vars = Object.assign({ darkMode: theme === "dark", fontFamily: "Inter, -apple-system, Segoe UI, Arial, sans-serif", fontSize: "14px" }, palettes[theme]);
      mermaid.initialize({
        startOnLoad: false,
        securityLevel: "strict",
        theme: "base",
        themeVariables: vars,
        flowchart: { htmlLabels: true, curve: "basis" },
        sequence: { useMaxWidth: true }
      });
      renderCount++;
      var pass = renderCount;
      return diagrams.reduce(function (chain, figure, n) {
        return chain.then(function () {
          if (pass !== renderCount) return null;
          var id = "diagram-" + n + "-" + pass;
          return mermaid.render(id, sources[n]).then(function (result) {
            if (pass !== renderCount) return;
            figure.innerHTML = result.svg;
            figure.classList.remove("rendering");
            var svg = figure.querySelector("svg");
            if (svg) {
              svg.setAttribute("role", "img");
              svg.setAttribute("aria-label", "Diagram " + (n + 1));
            }
          }).catch(function (error) {
            var leftover = document.getElementById("d" + id);
            if (leftover) leftover.remove();
            figure.classList.remove("rendering");
            if (!figure.querySelector(".mermaid-src")) {
              var pre = document.createElement("pre");
              pre.className = "mermaid-src";
              pre.textContent = sources[n];
              figure.innerHTML = "";
              figure.appendChild(pre);
            }
            if (!figure.querySelector(".diagram-error")) {
              var note = document.createElement("p");
              note.className = "diagram-error";
              note.textContent = "This diagram could not be drawn, so its source is shown instead.";
              figure.appendChild(note);
            }
            if (window.console) console.warn(error);
          });
        });
      }, Promise.resolve());
    };

    diagrams.forEach(function (figure) { figure.classList.add("rendering"); });
    loadScript(CDN.mermaid).then(function () {
      return document.fonts && document.fonts.ready ? document.fonts.ready : null;
    }).then(function () {
      themeListeners.push(renderAll);
      return renderAll(currentTheme());
    }).catch(function () {
      diagrams.forEach(function (figure) { figure.classList.remove("rendering"); });
    });
  }

  var tocLinks = Array.prototype.slice.call(document.querySelectorAll(".toc a"));
  if (tocLinks.length) {
    var targets = tocLinks.map(function (link) {
      return document.getElementById(decodeURIComponent(link.getAttribute("href").slice(1)));
    });
    var ticking = false;
    var updateToc = function () {
      ticking = false;
      var offset = parseFloat(getComputedStyle(root).scrollPaddingTop) || 120;
      var active = 0;
      for (var i = 0; i < targets.length; i++) {
        if (targets[i] && targets[i].getBoundingClientRect().top - offset <= 8) active = i;
      }
      if (window.innerHeight + window.scrollY >= document.documentElement.scrollHeight - 4) active = targets.length - 1;
      tocLinks.forEach(function (link, i) { link.classList.toggle("active", i === active); });
    };
    window.addEventListener("scroll", function () {
      if (!ticking) {
        ticking = true;
        window.requestAnimationFrame(updateToc);
      }
    }, { passive: true });
    updateToc();
  }

  var search = document.getElementById("search");
  var searchButton = document.querySelector(".search-button");
  var input = document.getElementById("search-input");
  var results = document.getElementById("search-results");
  var status = search ? search.querySelector(".search-status") : null;
  var closeButton = search ? search.querySelector(".search-close") : null;
  var index = null;
  var indexPromise = null;
  var selected = -1;
  var lastFocus = null;

  function loadIndex() {
    if (index) return Promise.resolve(index);
    if (!indexPromise) {
      indexPromise = fetch(siteRoot + "search.json").then(function (response) {
        if (!response.ok) throw new Error("No index");
        return response.json();
      }).catch(function () {
        return loadScript({ src: siteRoot + "assets/search-index.js" }).then(function () {
          return window.CRGP_SEARCH || [];
        });
      }).then(function (data) {
        index = data;
        return data;
      });
    }
    return indexPromise;
  }

  function normalise(text) {
    return text.toLowerCase().normalize("NFKD").replace(/[̀-ͯ]/g, "");
  }

  function query(text) {
    var terms = normalise(text).split(" ").filter(Boolean);
    if (!terms.length) return [];
    var found = [];
    index.forEach(function (page) {
      var title = normalise(page.t);
      var pageHit = terms.every(function (term) { return title.indexOf(term) !== -1; });
      if (pageHit) {
        found.push({ score: title.indexOf(terms[0]) === 0 ? 0 : 1, title: page.t, where: page.s, url: page.u });
      }
      page.h.forEach(function (heading) {
        var text = normalise(heading[0]);
        var combined = text + " " + title;
        if (terms.every(function (term) { return combined.indexOf(term) !== -1; })) {
          var inHeading = terms.every(function (term) { return text.indexOf(term) !== -1; });
          found.push({ score: inHeading ? 2 : 3, title: heading[0], where: page.t + " · " + page.s, url: page.u + "#" + heading[1] });
        }
      });
    });
    found.sort(function (a, b) { return a.score - b.score; });
    return found.slice(0, 30);
  }

  function select(n) {
    var items = results.querySelectorAll("li");
    if (!items.length) {
      selected = -1;
      input.removeAttribute("aria-activedescendant");
      return;
    }
    selected = (n + items.length) % items.length;
    Array.prototype.forEach.call(items, function (item, i) {
      item.setAttribute("aria-selected", i === selected ? "true" : "false");
    });
    input.setAttribute("aria-activedescendant", items[selected].id);
    items[selected].scrollIntoView({ block: "nearest" });
  }

  function show() {
    var text = input.value.trim();
    results.innerHTML = "";
    selected = -1;
    if (!text) {
      status.textContent = "";
      input.setAttribute("aria-expanded", "false");
      return;
    }
    loadIndex().then(function () {
      if (input.value.trim() !== text) return;
      var hits = query(text);
      results.innerHTML = "";
      hits.forEach(function (hit, i) {
        var li = document.createElement("li");
        li.id = "search-result-" + i;
        li.setAttribute("role", "option");
        li.setAttribute("aria-selected", "false");
        var link = document.createElement("a");
        link.href = siteRoot + hit.url;
        link.tabIndex = -1;
        var strong = document.createElement("strong");
        strong.textContent = hit.title;
        var span = document.createElement("span");
        span.textContent = hit.where;
        link.appendChild(strong);
        link.appendChild(span);
        li.appendChild(link);
        results.appendChild(li);
      });
      input.setAttribute("aria-expanded", hits.length ? "true" : "false");
      status.textContent = hits.length ? hits.length + (hits.length === 1 ? " result" : " results") : "No results for “" + text + "”";
      if (hits.length) select(0);
    }).catch(function () {
      status.textContent = "Search is unavailable.";
    });
  }

  function openSearch() {
    if (!search) return;
    lastFocus = document.activeElement;
    search.hidden = false;
    body.style.overflow = "hidden";
    input.focus();
    input.select();
    loadIndex();
  }

  function closeSearch() {
    if (!search || search.hidden) return;
    search.hidden = true;
    body.style.overflow = "";
    if (lastFocus && lastFocus.focus) lastFocus.focus();
  }

  if (search && input) {
    if (searchButton) searchButton.addEventListener("click", openSearch);
    if (closeButton) closeButton.addEventListener("click", closeSearch);
    search.addEventListener("click", function (event) {
      if (event.target === search) closeSearch();
    });
    input.addEventListener("input", show);
    search.addEventListener("keydown", function (event) {
      if (event.key === "Escape") {
        event.preventDefault();
        closeSearch();
      } else if (event.key === "ArrowDown") {
        event.preventDefault();
        select(selected + 1);
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        select(selected - 1);
      } else if (event.key === "Enter" && event.target === input) {
        var items = results.querySelectorAll("li a");
        if (selected >= 0 && items[selected]) {
          event.preventDefault();
          window.location.href = items[selected].href;
          closeSearch();
        }
      } else if (event.key === "Tab") {
        var focusable = [input, closeButton].filter(Boolean);
        var at = focusable.indexOf(document.activeElement);
        event.preventDefault();
        focusable[(at + (event.shiftKey ? focusable.length - 1 : 1)) % focusable.length].focus();
      }
    });
    results.addEventListener("click", function (event) {
      if (event.target.closest("a")) closeSearch();
    });
    document.addEventListener("keydown", function (event) {
      var tag = (event.target.tagName || "").toLowerCase();
      var typing = tag === "input" || tag === "textarea" || event.target.isContentEditable;
      if ((event.key === "/" && !typing) || ((event.key === "k" || event.key === "K") && (event.metaKey || event.ctrlKey))) {
        event.preventDefault();
        openSearch();
      }
    });
  }
})();
