// Add a link back to the landing page at the top of the sidebar. The landing page is the site
// root, one level up from the book (/guide/).
(function () {
  function addHomeLink() {
    var scroll = document.querySelector(".sidebar .sidebar-scrollbox");
    if (!scroll || scroll.querySelector(".sirene-home")) return;
    var a = document.createElement("a");
    a.className = "sirene-home";
    a.href = "../";
    a.textContent = "<- sirene home";
    scroll.insertBefore(a, scroll.firstChild);
  }
  // The drawing / `sirene text` tabs samples.py adds below each diagram block.
  function sampleTabs() {
    document.querySelectorAll(".sirene-sample").forEach(function (sample) {
      var views = sample.querySelectorAll(".sirene-view");
      views.forEach(function (view) {
        view.addEventListener("click", function () {
          views.forEach(function (v) {
            var on = v === view;
            v.classList.toggle("is-active", on);
            v.setAttribute("aria-selected", on ? "true" : "false");
          });
          sample.querySelectorAll(".sirene-pane").forEach(function (pane) {
            pane.hidden = pane.dataset.pane !== view.dataset.view;
          });
        });
      });
    });
  }
  // sirene-wasm, fetched on first use: sirene-wasm.js loads it, and pages.yml builds it into the
  // book as wasm/sirene.wasm.
  var loading = null;
  var ready = false;
  var instance = null;
  function sirene() {
    if (!loading) {
      var root = typeof path_to_root === "string" ? path_to_root : "";
      loading = fetch(root + "wasm/sirene.wasm")
        .then(function (r) {
          if (!r.ok) throw new Error("the in-browser renderer is not built into this copy of the docs");
          return SireneWasm.load(r);
        })
        .then(function (s) {
          ready = true;
          instance = s;
          loaded.forEach(function (f) {
            f();
          });
          return s;
        });
      loading.catch(function () {
        loading = null;
      });
    }
    return loading;
  }

  // Called once sirene is loaded: editors that were drawn plain color their source.
  var loaded = [];

  // The fonts the playground's panel offers and remembers: `editor` for the source, `diagram`
  // for the SVG, each a family (empty for the default) and a size in pixels (0 for the default).
  var FONTS_KEY = "sirene-fonts";
  var fonts = { editor: { family: "", size: 0 }, diagram: { family: "", size: 0 } };
  var fontListeners = [];
  try {
    var saved = JSON.parse(localStorage.getItem(FONTS_KEY));
    ["editor", "diagram"].forEach(function (k) {
      if (saved && saved[k]) {
        if (typeof saved[k].family === "string") fonts[k].family = saved[k].family.slice(0, 100);
        var n = Number(saved[k].size);
        if (n >= 6 && n <= 72) fonts[k].size = n;
      }
    });
  } catch (e) {
    // No storage, or a damaged value: the defaults.
  }
  function setFont(which, change) {
    Object.assign(fonts[which], change);
    try {
      localStorage.setItem(FONTS_KEY, JSON.stringify(fonts));
    } catch (e) {
      // Not remembered.
    }
    fontListeners.forEach(function (f) {
      f(which);
    });
  }

  // Shows a render's error or its first diagnostics in `status`, or hides it.
  function report(status, result) {
    var lines = result.ok ? [] : [result.error];
    result.diagnostics.slice(0, 3).forEach(function (d) {
      lines.push(d.severity + ": line " + d.line + ", column " + d.column + ": " + d.message);
    });
    if (result.diagnostics.length > 3) lines.push("and " + (result.diagnostics.length - 3) + " more");
    status.textContent = lines.join("\n");
    status.hidden = lines.length === 0;
    var error = !result.ok || result.diagnostics.some(function (d) {
      return d.severity === "error";
    });
    status.classList.toggle("is-error", error);
  }

  // Redraws `sample`'s drawing and ASCII panes from `editor` as it is typed in; `lang()` names
  // the source's language. Returns the function that redraws now.
  function live(sample, editor, status, lang, changed) {
    var img = sample.querySelector(".sirene-drawing img");
    var ascii = sample.querySelector(".sirene-ascii");
    var timer = null;
    var url = null;
    function draw() {
      timer = null;
      if (!ready) {
        status.textContent = "loading sirene...";
        status.hidden = false;
        status.classList.remove("is-error");
      }
      sirene().then(
        function (s) {
          var source = editor.value;
          var svg = s.render(source, {
            format: "svg",
            lang: lang(),
            theme: "dark",
            font: fonts.diagram.family,
            fontSize: fonts.diagram.size,
          });
          var text = s.render(source, { format: "text", lang: lang() });
          if (svg.ok) {
            if (url) URL.revokeObjectURL(url);
            url = URL.createObjectURL(new Blob([svg.output], { type: "image/svg+xml" }));
            img.src = url;
          }
          if (text.ok) ascii.textContent = text.output.replace(/\n+$/, "");
          report(status, svg);
          if (changed) changed(source);
        },
        function (e) {
          status.textContent = e.message;
          status.hidden = false;
          status.classList.add("is-error");
        }
      );
    }
    editor.addEventListener("input", function () {
      if (timer) clearTimeout(timer);
      timer = setTimeout(draw, 150);
    });
    // The diagram's font changed: draw again, now.
    fontListeners.push(function (which) {
      if (which === "diagram" && editor.isConnected) draw();
    });
    return draw;
  }

  function element(tag, className, text) {
    var e = document.createElement(tag);
    if (className) e.className = className;
    if (text) e.textContent = text;
    return e;
  }

  // The source's editor: a textarea over a `pre` that shows the same text in color. Returns the
  // textarea; its `root` is the element to put in the page, and `language` (a function that
  // names the source's language) says how to color it.
  function editor(source, language) {
    var root = element("div", "sirene-editor");
    var colors = element("pre", "sirene-highlight");
    colors.setAttribute("aria-hidden", "true");
    var e = element("textarea", "sirene-source");
    e.spellcheck = false;
    e.wrap = "off";
    e.value = source;
    e.rows = Math.min(30, Math.max(4, source.split("\n").length + 1));
    e.setAttribute("aria-label", "Diagram source");
    root.append(colors, e);
    e.root = root;
    // The colors are redrawn on every input: the textarea's own text is transparent.
    function paint() {
      var text = e.value;
      var spans = instance ? instance.highlight(text, { lang: language ? language() : "detect" }) : [];
      var parts = document.createDocumentFragment();
      var at = 0;
      spans.forEach(function (s) {
        if (s.start < at || s.end > text.length) return;
        if (s.start > at) parts.append(text.slice(at, s.start));
        parts.append(element("span", "hl-" + s.class, text.slice(s.start, s.end)));
        at = s.end;
      });
      parts.append(text.slice(at) + "\n");
      colors.replaceChildren(parts);
      scroll();
    }
    function scroll() {
      colors.scrollTop = e.scrollTop;
      colors.scrollLeft = e.scrollLeft;
    }
    e.addEventListener("input", paint);
    e.addEventListener("scroll", scroll);
    e.paint = paint;
    complete(e, root, language);
    loaded.push(paint);
    // The editor's own font.
    function look() {
      // One quoted family: the CSS lists the defaults after it.
      var family = fonts.editor.family.replace(/["\\\u0000-\u001f\u007f]/g, "");
      if (family) root.style.setProperty("--sirene-font", '"' + family + '"');
      else root.style.removeProperty("--sirene-font");
      root.style.setProperty("--sirene-size", fonts.editor.size ? fonts.editor.size + "px" : "14px");
    }
    look();
    fontListeners.push(function (which) {
      if (which === "editor") look();
    });
    paint();
    return e;
  }

  // Completion in the textarea `e` (LSP-9): a list under the caret after a letter or one of
  // `\ ! # % : = @`, or on Ctrl+Space. Up and Down choose, Enter or Tab inserts, Escape closes.
  function complete(e, root, language) {
    var menu = element("ul", "sirene-complete");
    menu.setAttribute("role", "listbox");
    menu.hidden = true;
    root.append(menu);
    var items = [];
    var chosen = 0;
    var canvas = null;
    function close() {
      menu.hidden = true;
      items = [];
    }
    // Where the caret's line ends, in pixels from the editor's corner. The font is monospace.
    function caret() {
      var style = getComputedStyle(e);
      canvas = canvas || document.createElement("canvas").getContext("2d");
      canvas.font = style.font;
      var width = canvas.measureText("M").width;
      var line = parseFloat(style.lineHeight) || parseFloat(style.fontSize) * 1.45;
      var before = e.value.slice(0, e.selectionStart);
      var row = before.split("\n").length - 1;
      var col = 0;
      for (var ch of before.slice(before.lastIndexOf("\n") + 1)) {
        col = ch === "\t" ? col + 4 - (col % 4) : col + 1;
      }
      return {
        left: parseFloat(style.paddingLeft) + col * width - e.scrollLeft,
        top: parseFloat(style.paddingTop) + (row + 1) * line - e.scrollTop,
      };
    }
    // Under the caret, which moves when the textarea scrolls.
    function place() {
      var at = caret();
      menu.style.left = Math.max(0, at.left) + "px";
      menu.style.top = at.top + "px";
    }
    function show() {
      menu.replaceChildren();
      items.forEach(function (item, i) {
        var li = element("li", "kind-" + item.kind);
        li.setAttribute("role", "option");
        li.setAttribute("aria-selected", String(i === chosen));
        li.append(element("span", "label", item.label));
        if (item.detail) li.append(element("span", "detail", item.detail));
        li.addEventListener("mousedown", function (ev) {
          ev.preventDefault();
          accept(i);
        });
        menu.append(li);
      });
      place();
      menu.hidden = false;
      if (menu.children[chosen]) menu.children[chosen].scrollIntoView({ block: "nearest" });
    }
    function suggest() {
      if (!instance || e.selectionStart !== e.selectionEnd) return close();
      var lang = language ? language() : "detect";
      items = instance.complete(e.value, e.selectionStart, { lang: lang }).slice(0, 100);
      chosen = 0;
      if (items.length) show();
      else close();
    }
    function accept(i) {
      var item = items[i];
      close();
      if (!item) return;
      e.setRangeText(item.label, item.start, item.end, "end");
      // Colors and redraws as typing does; with no `inputType` it does not suggest again.
      e.dispatchEvent(new Event("input"));
      e.focus();
    }
    e.addEventListener("input", function (ev) {
      var typed = ev.inputType === "insertText" && ev.data && ev.data.length === 1 ? ev.data : "";
      if (/^[\p{L}_\\!#%:=@]$/u.test(typed)) suggest();
      else if (!menu.hidden && ev.inputType === "deleteContentBackward") suggest();
      else close();
    });
    e.addEventListener("keydown", function (ev) {
      // Keys an input method is composing with are its own.
      if (ev.isComposing) return;
      if (menu.hidden) {
        if (ev.key === " " && ev.ctrlKey) {
          ev.preventDefault();
          suggest();
        }
        return;
      }
      if (ev.key === "ArrowDown" || ev.key === "ArrowUp") {
        ev.preventDefault();
        chosen = (chosen + (ev.key === "ArrowDown" ? 1 : items.length - 1)) % items.length;
        show();
      } else if (ev.key === "Enter" || ev.key === "Tab") {
        ev.preventDefault();
        accept(chosen);
      } else if (ev.key === "Escape") {
        ev.preventDefault();
        close();
      } else if (ev.key === "ArrowLeft" || ev.key === "ArrowRight" || ev.key === "Home" || ev.key === "End") {
        close();
      }
    });
    e.addEventListener("blur", close);
    // A click moves the caret away from the word.
    e.addEventListener("mousedown", close);
    e.addEventListener("scroll", function () {
      if (!menu.hidden) place();
    });
  }

  // An "edit" button on each sample: swaps the code block above it for an editor and redraws the
  // sample as the source changes. Once editing, the button resets the source.
  function editableSamples() {
    document.querySelectorAll(".sirene-sample[data-lang]").forEach(function (sample) {
      var pre = sample.previousElementSibling;
      if (!pre || pre.tagName !== "PRE") return;
      var original = pre.textContent.replace(/\n$/, "");
      var button = element("button", "sirene-view sirene-edit", "edit");
      button.type = "button";
      sample.querySelector(".sirene-sample-bar").appendChild(button);
      var input = null;
      var draw = null;
      button.addEventListener("click", function () {
        if (!input) {
          input = editor(original, function () {
            return sample.dataset.lang;
          });
          var status = element("pre", "sirene-status");
          status.hidden = true;
          pre.hidden = true;
          pre.parentNode.insertBefore(input.root, pre.nextSibling);
          sample.querySelector(".sirene-sample-bar").after(status);
          draw = live(sample, input, status, function () {
            return sample.dataset.lang;
          });
          button.textContent = "reset";
          input.focus();
        } else {
          input.value = original;
          input.paint();
        }
        draw();
      });
    });
  }

  // URL-safe base64 of UTF-8, for the playground's shareable link.
  function encode(text) {
    var bytes = new TextEncoder().encode(text);
    var s = "";
    for (var i = 0; i < bytes.length; i++) s += String.fromCharCode(bytes[i]);
    return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  }
  function decode(text) {
    var s = atob(text.replace(/-/g, "+").replace(/_/g, "/"));
    var bytes = new Uint8Array(s.length);
    for (var i = 0; i < s.length; i++) bytes[i] = s.charCodeAt(i);
    return new TextDecoder().decode(bytes);
  }

  // The playground's starting diagram in each language.
  var SAMPLES = {
    mermaid: [
      "flowchart TD",
      "  edit[Edit the source] --> draw{{sirene draws it}}",
      "  draw --> ok{Looks right?}",
      "  ok -->|no| edit",
      "  ok -->|yes| out([SVG, PNG, or text])",
    ].join("\n"),
    plantuml: [
      "@startuml",
      "actor User",
      "participant Web",
      "database Orders",
      "User -> Web : place order",
      "Web -> Orders : insert",
      "Orders --> Web : id",
      "Web --> User : confirmation",
      "@enduml",
    ].join("\n"),
    dot: [
      "digraph build {",
      "  rankdir=LR",
      "  node [shape=box]",
      '  src [label="sources"]',
      "  subgraph cluster_crates {",
      '    label="crates"',
      "    core -> gui",
      "    core -> cli",
      "    gui -> cli",
      "  }",
      "  src -> core",
      '  cli -> release [label="tag"]',
      "}",
    ].join("\n"),
  };

  var LANGS = [
    ["mermaid", "Mermaid"],
    ["plantuml", "PlantUML"],
    ["dot", "Graphviz DOT"],
  ];

  // Common families to suggest; any installed family can be typed.
  var FAMILIES = {
    editor: ["JetBrains Mono", "Fira Code", "Source Code Pro", "Menlo", "Consolas", "Courier New", "monospace"],
    diagram: ["Arial", "Helvetica", "Georgia", "Times New Roman", "Verdana", "Trebuchet MS", "Courier New", "sans-serif", "serif"],
  };

  // The font controls above the playground: a family and a size for the editor and the diagram,
  // kept in localStorage. A browser draws an SVG shown as an image with installed fonts only.
  function fontPanel() {
    var panel = element("div", "sirene-fonts");
    [["editor", "Editor font"], ["diagram", "Diagram font"]].forEach(function (f) {
      var which = f[0];
      var list = element("datalist");
      list.id = "sirene-families-" + which;
      FAMILIES[which].forEach(function (name) {
        var o = element("option");
        o.value = name;
        list.appendChild(o);
      });
      var family = element("input", "sirene-font-family");
      family.type = "text";
      family.placeholder = f[1] + " (default)";
      family.setAttribute("aria-label", f[1]);
      family.setAttribute("list", list.id);
      family.value = fonts[which].family;
      family.addEventListener("change", function () {
        setFont(which, { family: family.value.trim().slice(0, 100) });
      });
      var size = element("input", "sirene-font-size");
      size.type = "number";
      size.min = 6;
      size.max = 72;
      size.placeholder = "size";
      size.setAttribute("aria-label", f[1] + " size");
      size.value = fonts[which].size || "";
      size.addEventListener("change", function () {
        var n = Number(size.value);
        setFont(which, { size: n >= 6 && n <= 72 ? n : 0 });
      });
      panel.append(family, list, size);
    });
    var reset = element("button", "sirene-view", "reset fonts");
    reset.type = "button";
    reset.addEventListener("click", function () {
      setFont("editor", { family: "", size: 0 });
      setFont("diagram", { family: "", size: 0 });
      panel.querySelectorAll("input").forEach(function (i) {
        if (i.type !== "hidden") i.value = "";
      });
    });
    panel.appendChild(reset);
    return panel;
  }

  // The playground page's editor: the source and its language are kept in the URL's fragment
  // (#lang:base64), so a link to the page opens the same diagram. Each language keeps its own
  // source, which switching back to it restores.
  function playground() {
    var mount = document.getElementById("sirene-playground");
    if (!mount) return;
    var sources = Object.assign({}, SAMPLES);
    var lang = "mermaid";
    var hash = location.hash.match(/^#(mermaid|plantuml|dot):([A-Za-z0-9_-]*)$/);
    if (hash) {
      try {
        sources[hash[1]] = decode(hash[2]);
        lang = hash[1];
      } catch (e) {
        // A damaged link opens the default diagram.
      }
    }
    mount.textContent = "";
    var select = element("select", "sirene-lang");
    select.setAttribute("aria-label", "Language");
    LANGS.forEach(function (l) {
      var o = element("option", null, l[1]);
      o.value = l[0];
      select.appendChild(o);
    });
    select.value = lang;
    var input = editor(sources[lang], function () {
      return select.value;
    });
    input.rows = 14;
    var sample = element("div", "sirene-sample");
    var bar = element("div", "sirene-sample-bar");
    bar.setAttribute("role", "tablist");
    bar.setAttribute("aria-label", "Output");
    [["drawing", "drawing"], ["ascii", "sirene text"]].forEach(function (v, i) {
      var b = element("button", "sirene-view" + (i === 0 ? " is-active" : ""), v[1]);
      b.type = "button";
      b.setAttribute("role", "tab");
      b.setAttribute("aria-selected", i === 0 ? "true" : "false");
      b.dataset.view = v[0];
      bar.appendChild(b);
    });
    bar.appendChild(select);
    var status = element("pre", "sirene-status");
    status.hidden = true;
    var drawing = element("div", "sirene-pane sirene-drawing");
    drawing.dataset.pane = "drawing";
    var img = element("img");
    img.alt = "the drawing of the source";
    drawing.appendChild(img);
    var ascii = element("pre", "sirene-pane sirene-ascii");
    ascii.dataset.pane = "ascii";
    ascii.hidden = true;
    sample.append(bar, status, drawing, ascii);
    mount.before(fontPanel());
    mount.append(input.root, sample);
    var draw = live(
      sample,
      input,
      status,
      function () {
        return select.value;
      },
      function (src) {
        history.replaceState(null, "", "#" + select.value + ":" + encode(src));
      }
    );
    select.addEventListener("change", function () {
      sources[lang] = input.value;
      lang = select.value;
      input.value = sources[lang];
      input.paint();
      draw();
    });
    draw();
  }

  function init() {
    addHomeLink();
    playground();
    sampleTabs();
    editableSamples();
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
