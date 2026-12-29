// Renders each file in examples/, and a gantt chart (which reads the date), as SVG, ASCII, and
// PNG with sirene-wasm built for wasm32-unknown-unknown, through the docs site's loader
// (docs/assets/sirene-wasm.js), under Node (WORKSP-11), then checks the loader's `renderAll` on
// a stand-in document and `load`'s inputs. Any failure fails the script.
//
//   cargo build -p sirene-wasm --features png --target wasm32-unknown-unknown
//   node scripts/wasm-test.mjs [target/wasm32-unknown-unknown/debug/sirene_wasm.wasm]
import { readdirSync, readFileSync } from "node:fs";
import { extname, join } from "node:path";

await import("../docs/assets/sirene-wasm.js");

const path = process.argv[2] ?? "target/wasm32-unknown-unknown/debug/sirene_wasm.wasm";
const sirene = await globalThis.SireneWasm.load(readFileSync(path));

const LANGS = { ".mmd": "mermaid", ".dot": "dot", ".puml": "plantuml" };
const sources = readdirSync("examples")
  .filter((name) => LANGS[extname(name)])
  .sort()
  .map((name) => [name, LANGS[extname(name)], readFileSync(join("examples", name), "utf8")]);
sources.push(["gantt", "mermaid", "gantt\n  title Plan\n  section A\n  Task :a1, 2026-01-01, 3d\n"]);

let failed = 0;
function check(name, what, pass, detail) {
  if (!pass) {
    console.error(`${name}: ${what}: ${detail}`);
    failed++;
  }
}

for (const [name, lang, src] of sources) {
  const svg = sirene.render(src, { format: "svg", lang, theme: "light" });
  check(name, "svg", svg.ok && svg.output.startsWith("<svg"), svg.error);
  const errors = svg.diagnostics.filter((d) => d.severity === "error");
  check(name, "diagnostics", errors.length === 0, JSON.stringify(errors));
  const ascii = sirene.render(src, { format: "ascii", lang });
  check(name, "ascii", ascii.ok && ascii.output.length > 0 && /^[\x20-\x7e\n]*$/.test(ascii.output), ascii.error);
  const boxed = sirene.render(src, { format: "text", lang });
  check(name, "text", boxed.ok && boxed.output.length > 0, boxed.error);
  const png = sirene.render(src, { format: "png", lang, theme: "dark" });
  const sig = png.ok && Buffer.from(png.output.subarray(0, 4)).toString("latin1");
  check(name, "png", sig === "\x89PNG", png.error);
}

// A Visio package (the fuzz seed, two pages) is drawn from bytes, by `lang` or by its magic, and
// `page` picks one of its pages.
const vsdx = readFileSync("fuzz/corpus/visio/two-pages-deflated");
for (const options of [{ lang: "visio" }, {}]) {
  const first = sirene.render(vsdx, { format: "svg", ...options });
  check("vsdx", "svg", first.ok && first.output.startsWith("<svg") && first.pages === 2, first.error);
  const second = sirene.render(vsdx, { format: "svg", page: 1, ...options });
  check("vsdx", "page 2", second.ok && second.output !== first.output, second.error);
}
const past = sirene.render(vsdx, { format: "svg", page: 5 });
check("vsdx", "page range", !past.ok && past.pages === 2 && past.error.includes("has 2 pages"), past.error);
for (const page of [-1, 1.5, "x", 2 ** 32]) {
  let message = "";
  try {
    sirene.render(vsdx, { page });
  } catch (e) {
    message = e.message;
  }
  check("vsdx", `page ${page}`, message.includes("page is a whole number"), message);
}
// Any other source has one page, and one that cannot be read has none.
const single = sirene.render("flowchart LR\n  a\n", { page: 1 });
check("pages", "text", !single.ok && single.pages === 1 && single.error.endsWith("has 1 page"), single.error);
const unread = sirene.render(new Uint8Array([0xff]), { lang: "mermaid" });
check("pages", "unread", !unread.ok && unread.pages === 0, JSON.stringify(unread));
check("vsdx", "ascii", !sirene.render(vsdx, { format: "ascii" }).ok, "drew text");
check("vsdx", "text", !sirene.render(vsdx, { format: "text" }).ok, "drew text");

// `highlight` returns the spans to color, as offsets into the string in UTF-16 units.
const spans = sirene.highlight("%% \u{1F600}\nflowchart LR\n  a --> b\n", { lang: "mermaid" });
check("highlight", "comment", spans[0]?.class === "comment" && spans[0].start === 0 && spans[0].end === 5, JSON.stringify(spans));
check("highlight", "keyword", spans.some((s) => s.class === "keyword" && s.start === 6 && s.end === 15), JSON.stringify(spans));
check("highlight", "no spans", sirene.highlight(vsdx, { lang: "visio" }).length === 0, "colored a package");

// `complete` returns the items at an offset, replacing ranges in UTF-16 units.
const src = "%% \u{1F600}\nflowchart LR\n  su";
const items = sirene.complete(src, src.length, { lang: "mermaid" });
check("complete", "keyword", items.length === 1 && items[0].label === "subgraph" && items[0].kind === "keyword", JSON.stringify(items));
check("complete", "range", items[0]?.start === src.length - 2 && items[0]?.end === src.length, JSON.stringify(items));
check("complete", "tex", sirene.complete("\\alph", 5, { lang: "latex" })[0]?.detail === "\u03b1", "no \\alpha");

// A font family and size reach the SVG.
const styled = sirene.render("flowchart LR\n  a\n", { format: "svg", font: "Fira Code", fontSize: 20 });
check("font", "family", styled.ok && styled.output.includes("font-family=\"'Fira Code', "), styled.output);
check("font", "size", styled.output.includes("font-size=\"20\""), styled.output);
const plain = sirene.render("flowchart LR\n  a\n", { format: "svg" });
check("font", "reset", !plain.output.includes("Fira Code") && !plain.output.includes("font-size=\"20\""), plain.output);
for (const fontSize of [3, 201, -1, "big"]) {
  let message = "";
  try {
    sirene.render("flowchart LR\n  a\n", { fontSize });
  } catch (e) {
    message = e.message;
  }
  check("font", `size ${fontSize}`, message.includes("4 to 200"), message);
}
check("font", "size 0", sirene.render("flowchart LR\n  a\n", { fontSize: 0 }).output === plain.output, "not the default");

// The theme is light unless `theme` says otherwise, as in `renderAll` and the CLI.
const light = sirene.render("flowchart LR\n  a\n", { theme: "light" });
const dark = sirene.render("flowchart LR\n  a\n", { theme: "dark" });
check("theme", "default", plain.output === light.output && plain.output !== dark.output, plain.output);

// `background` replaces the theme's, and is not kept for the next drawing.
const clear = sirene.render("flowchart LR\n  a\n", { background: "transparent" });
check("background", "transparent", clear.ok && !clear.output.includes('height="100%"'), clear.output);
check("background", "reset", sirene.render("flowchart LR\n  a\n").output === plain.output, "kept");
const wrong = sirene.render("flowchart LR\n  a\n", { background: "nope" });
check("background", "unknown", !wrong.ok && wrong.error.includes("nope"), wrong.error);

// The type declarations name every method, language, and format of the loader.
const types = readFileSync("wasm/npm/sirene-wasm.d.ts", "utf8");
const loader = readFileSync("docs/assets/sirene-wasm.js", "utf8");
const methods = Object.keys(Object.getPrototypeOf(sirene)).filter((m) => m !== "exports");
check("types", "methods", methods.length >= 4, methods.join());
for (const m of methods) check("types", m, types.includes(`    ${m}(`), "not declared");
for (const table of ["FORMATS", "LANGS", "THEMES"]) {
  const keys = [...loader.match(new RegExp(`var ${table} = {(.*)}`))[1].matchAll(/(\w+):/g)];
  check("types", table, keys.length > 1, "no values found");
  for (const [, k] of keys) check("types", k, types.includes(`"${k}"`), "not declared");
}

// Diagnostics carry their 1-based line and column.
const bad = sirene.render("flowchart LR\n  a --> \n", { format: "svg" });
check("bad", "diagnostics", bad.diagnostics[0]?.line === 2, JSON.stringify(bad.diagnostics));

// `renderAll` on a stand-in document: the selector it asks for, a drawn code block, a drawn
// mermaid.js block, and a block it cannot draw (an unknown language).
const doc = {
  createElement: () => ({}),
  query: null,
  querySelectorAll(selector) {
    this.query = selector;
    return this.blocks;
  },
};
function block(tagName, className, text) {
  const el = { tagName, className, textContent: text, ownerDocument: doc, attrs: {} };
  el.setAttribute = (k, v) => (el.attrs[k] = v);
  el.replaceWith = (img) => (el.replacedBy = img);
  return el;
}
const pre = block("PRE", "", "");
const code = block("CODE", "language-dot", "digraph { a -> b }");
code.parentNode = pre;
const mermaid = block("PRE", "mermaid", "flowchart LR\n  a --> b\n");
const named = block("PRE", "mermaid", "flowchart LR\n  accTitle: Orders #amp; \"pay\" <now>\n  a\n");
const unknown = block("CODE", "language-nope", "x");
unknown.parentNode = block("PRE", "", "");
doc.blocks = [code, mermaid, named];
const all = sirene.renderAll(doc, { font: "Fira Code", fontSize: 20 });
check("renderAll", "selector", doc.query.includes("pre > code.language-plantuml") && doc.query.includes("div.mermaid"), doc.query);
check("renderAll", "drawn", all.drawn === 3 && all.failed.length === 0,
  `drawn ${all.drawn}, errors ${all.failed.map((f) => f.error)}`);
const img = pre.replacedBy;
check("renderAll", "img", img?.className === "sirene-diagram" && img.alt === "dot diagram"
  && decodeURIComponent(img.src.split(",")[1]).startsWith("<svg"), JSON.stringify(img));
check("renderAll", "font", decodeURIComponent(img.src).includes("'Fira Code'"), img.src);
check("renderAll", "mermaid", mermaid.replacedBy?.alt === "mermaid diagram", "not replaced");
check("renderAll", "accTitle", named.replacedBy?.alt === 'Orders & "pay" <now>', named.replacedBy?.alt);
// One block it cannot draw does not stop the others.
const after = block("PRE", "mermaid", "flowchart LR\n  c\n");
doc.blocks = [unknown, after];
const some = sirene.renderAll(doc);
check("renderAll", "failed", some.drawn === 1 && some.failed[0]?.element === unknown.parentNode
  && unknown.parentNode.attrs["data-sirene-error"]?.includes("unknown language"),
  `drawn ${some.drawn}, errors ${some.failed.map((f) => f.error)}`);

// `load` takes a Response or a promise of one, and names a failed fetch.
const bytes = readFileSync(path);
const fromResponse = await globalThis.SireneWasm.load(Promise.resolve(new Response(bytes)));
check("load", "response", fromResponse.render("flowchart LR\n  a\n").ok, "did not draw");
const like = { ok: true, status: 200, url: "", arrayBuffer: async () => new Uint8Array(bytes).buffer };
const fromLike = await globalThis.SireneWasm.load(like);
check("load", "response-like", fromLike.render("flowchart LR\n  a\n").ok, "did not draw");
const missing = await globalThis.SireneWasm.load(new Response("", { status: 404 })).then(
  () => "loaded",
  (e) => e.message
);
check("load", "404", missing.includes("404"), missing);

if (failed) process.exit(1);
console.log(`sirene-wasm rendered ${sources.length} sources`);
