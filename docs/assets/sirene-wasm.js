// Loads sirene-wasm (wasm/src/lib.rs) and draws diagrams with it. Shared by the docs site
// (custom.js), scripts/wasm-test.mjs, and pages that embed sirene (the release's
// sirene-wasm-X.Y.Z.tar.gz and the @jaemk/sirene npm package; see docs/src/embedding.md), so it
// is a plain script that sets `globalThis.SireneWasm` (and `module.exports` under CommonJS).
//
//   var sirene = await SireneWasm.load(fetch("sirene.wasm"));
//   var r = sirene.render(source, { format: "svg", lang: "mermaid", theme: "light" });
//   // r.ok, r.output (a string, or a Uint8Array for "png"), r.error, r.diagnostics, r.pages
//   // r.diagnostics: [{ severity, line, column, message }], column in UTF-16 units from 1
//   // options.font names a font family for the SVG's text, options.fontSize sets its pixels, and
//   // options.background is a CSS color, such as "transparent", instead of the theme's.
//   sirene.highlight(source, { lang: "mermaid" }); // [{ start, end, class }], to color source
//   sirene.complete(source, offset, { lang: "mermaid" }); // [{ label, kind, detail, start, end }]
//   sirene.renderAll(); // replaces each diagram block on the page with its drawing
(function (root) {
  var FORMATS = { svg: 0, ascii: 1, png: 2, text: 3 };
  var LANGS = { detect: 0, mermaid: 1, dot: 2, graphviz: 2, plantuml: 3, puml: 3, latex: 4, tex: 4, visio: 5, vsdx: 5 };
  var THEMES = { light: 0, dark: 1 };

  function code(table, name, what) {
    if (!Object.prototype.hasOwnProperty.call(table, name)) {
      throw new Error("sirene: unknown " + what + " " + JSON.stringify(name));
    }
    return table[name];
  }

  function Sirene(module) {
    this.module = module;
    this.instance = null;
  }

  Sirene.prototype.exports = function () {
    if (!this.instance) this.instance = new WebAssembly.Instance(this.module, {});
    return this.instance.exports;
  };

  Sirene.prototype.render = function (source, options) {
    options = options || {};
    var format = code(FORMATS, options.format || "svg", "format");
    var lang = code(LANGS, options.lang || "detect", "language");
    var theme = code(THEMES, options.theme || "light", "theme");
    var size = options.fontSize || 0; // 0 is the default, as "" is for the other options.
    if (size && !(size >= 4 && size <= 200)) {
      throw new Error("sirene: fontSize is 4 to 200, not " + size);
    }
    var page = options.page || 0;
    if (!(Number.isInteger(page) && page >= 0 && page < 65536)) {
      throw new Error("sirene: page is a whole number from 0 to 65535, not " + page);
    }
    // A Visio .vsdx is binary: pass its bytes (a Uint8Array) with lang "visio", or let the
    // "PK" magic detect it. `page` (from 0) picks one of its pages; `pages` is the count.
    var bytes = typeof source === "string" ? new TextEncoder().encode(source) : new Uint8Array(source);
    var x = this.exports();
    var status;
    var pages;
    try {
      var at = x.input(bytes.length);
      new Uint8Array(x.memory.buffer, at, bytes.length).set(bytes);
      x.set_page(page);
      var family = new TextEncoder().encode(options.font || "");
      // `font` may grow memory, detaching an earlier `memory.buffer`: call it first.
      var fp = x.font(family.length);
      new Uint8Array(x.memory.buffer, fp, family.length).set(family);
      var color = new TextEncoder().encode(options.background || "");
      var cp = x.background(color.length);
      new Uint8Array(x.memory.buffer, cp, color.length).set(color);
      x.set_font_size(size);
      status = x.render(format, lang, theme);
      pages = x.page_count();
    } catch (e) {
      // A panic traps and may leave the instance's state half-written: start a new one.
      this.instance = null;
      return { ok: false, output: null, error: "sirene crashed drawing this source", diagnostics: [], pages: 0 };
    }
    // Read after the call: memory may have grown, which detaches earlier views.
    var out = new Uint8Array(x.memory.buffer, x.output_ptr(), x.output_len()).slice();
    var diagnostics = JSON.parse(
      new TextDecoder().decode(new Uint8Array(x.memory.buffer, x.diagnostics_ptr(), x.diagnostics_len()))
    );
    var text = format === FORMATS.png && status === 0 ? null : new TextDecoder().decode(out);
    return {
      ok: status === 0,
      output: status === 0 ? (text === null ? out : text) : null,
      error: status === 0 ? null : text,
      diagnostics: diagnostics,
      pages: pages,
    };
  };

  // The spans of `source` to color: `[{ start, end, class }]`, in order, with `start` and `end`
  // offsets into the string (UTF-16 code units) and `class` `keyword`, `comment`, `meta`,
  // `string`, `number`, `operator`, `punctuation`, `name`, or `attribute`. Text between spans is
  // plain. `options.lang` is as for `render`, except that `visio` has no spans.
  Sirene.prototype.highlight = function (source, options) {
    options = options || {};
    var lang = code(LANGS, options.lang || "detect", "language");
    var bytes = new TextEncoder().encode(source);
    var x = this.exports();
    try {
      var at = x.input(bytes.length);
      new Uint8Array(x.memory.buffer, at, bytes.length).set(bytes);
      x.highlight(lang);
    } catch (e) {
      this.instance = null;
      return [];
    }
    var json = new TextDecoder().decode(new Uint8Array(x.memory.buffer, x.highlight_ptr(), x.highlight_len()));
    return JSON.parse(json).map(function (s) {
      return { start: s[0], end: s[1], class: s[2] };
    });
  };

  // The completions at `offset` in `source` (LSP-9): `[{ label, kind, detail, start, end }]`,
  // where `start..end` is the text before `offset` that `label` replaces, both offsets into the
  // string (UTF-16 code units), `kind` names what the item is (`keyword`, `name`, `shape`,
  // `attribute`, `command`, ...), and `detail` is one line about it or null. `options.lang` is as
  // for `highlight`.
  Sirene.prototype.complete = function (source, offset, options) {
    options = options || {};
    var lang = code(LANGS, options.lang || "detect", "language");
    var bytes = new TextEncoder().encode(source);
    var x = this.exports();
    try {
      var at = x.input(bytes.length);
      new Uint8Array(x.memory.buffer, at, bytes.length).set(bytes);
      x.complete(lang, offset);
    } catch (e) {
      this.instance = null;
      return [];
    }
    return JSON.parse(new TextDecoder().decode(new Uint8Array(x.memory.buffer, x.complete_ptr(), x.complete_len())));
  };

  // The diagram's `accTitle`, which `svg` has as the root's title.
  function accessibleTitle(svg) {
    var title = /^<svg [^>]*>\s*<title>([^<]*)<\/title>/.exec(svg);
    var chars = { lt: "<", gt: ">", quot: '"', amp: "&" };
    return title && title[1].replace(/&(lt|gt|quot|amp);/g, function (_, name) { return chars[name]; });
  }

  // The diagram blocks `renderAll` draws: Markdown renderers' `<pre><code class="language-X">`,
  // and mermaid.js's `<pre class="mermaid">` and `<div class="mermaid">`.
  var BLOCKS = [
    "pre > code.language-mermaid",
    "pre > code.language-plantuml",
    "pre > code.language-puml",
    "pre > code.language-dot",
    "pre > code.language-graphviz",
    "pre.mermaid",
    "div.mermaid",
  ].join(", ");

  // Replaces each diagram block under `scope` (default: the document) with an
  // `<img class="sirene-diagram">` of its SVG, with `options.theme`, `background`, `font`, and
  // `fontSize` as for `render`. A block sirene cannot draw stays as it is, with the error in its
  // `data-sirene-error` attribute.
  // Returns { drawn, failed: [{ element, error }] }.
  Sirene.prototype.renderAll = function (scope, options) {
    options = options || {};
    var self = this;
    var drawn = 0;
    var failed = [];
    (scope || document).querySelectorAll(BLOCKS).forEach(function (el) {
      var isCode = el.tagName === "CODE";
      var block = isCode ? el.parentNode : el;
      var lang = isCode ? el.className.match(/language-(\w+)/)[1] : "mermaid";
      var r;
      try {
        r = self.render(el.textContent, {
          lang: lang,
          theme: options.theme,
          background: options.background,
          font: options.font,
          fontSize: options.fontSize,
        });
      } catch (e) {
        r = { ok: false, error: e.message };
      }
      if (!r.ok) {
        block.setAttribute("data-sirene-error", r.error);
        failed.push({ element: block, error: r.error });
        return;
      }
      var img = block.ownerDocument.createElement("img");
      img.className = "sirene-diagram";
      img.alt = accessibleTitle(r.output) || lang + " diagram";
      img.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(r.output);
      block.replaceWith(img);
      drawn++;
    });
    return { drawn: drawn, failed: failed };
  };

  root.SireneWasm = {
    // `source` is the module's bytes (an ArrayBuffer or typed array), a fetch Response, or a
    // promise of either.
    load: async function (source) {
      source = await source;
      var bytes = source;
      // A Response, whichever realm or fetch it comes from, or a Blob.
      if (source && typeof source.arrayBuffer === "function") {
        if (source.ok === false) throw new Error("sirene: could not fetch " + source.url + ": " + source.status);
        bytes = await source.arrayBuffer();
      }
      return new Sirene(await WebAssembly.compile(bytes));
    },
  };
  // CommonJS (the npm package's `require("@jaemk/sirene")`, or its default import).
  if (typeof module === "object" && module.exports) module.exports = root.SireneWasm;
})(globalThis);
