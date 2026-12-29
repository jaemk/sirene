// Types for sirene-wasm.js. Every option is described at
// https://jaemk.github.io/sirene/guide/embedding.html#reference

export = SireneWasm;
export as namespace SireneWasm;

declare global {
  // Empty where the DOM's types are not loaded, as in Node; merged with them where they are.
  interface Element {}
  interface ParentNode {}
}

declare namespace SireneWasm {
  /** Compiles the module from its bytes, a fetch `Response`, or a promise of either. */
  function load(source: Module | PromiseLike<Module>): Promise<Sirene>;

  type Module = ArrayBuffer | ArrayBufferView | FetchResponse;

  /** The parts of a fetch `Response` that `load` reads. */
  interface FetchResponse {
    readonly ok: boolean;
    readonly status: number;
    readonly url: string;
    arrayBuffer(): Promise<ArrayBuffer>;
  }

  interface Sirene {
    /** Draws a source. Mistakes in it are in `diagnostics`; the diagram is still drawn. */
    render(source: string | ArrayBuffer | Uint8Array, options?: RenderOptions): Drawing<string>;
    /** Only in a module built with the `png` feature, which the released one is not. */
    render(
      source: string | ArrayBuffer | Uint8Array,
      options: Omit<RenderOptions, "format"> & { format: "png" }
    ): Drawing<Uint8Array>;
    /** The spans of a source to color, in order. */
    highlight(source: string, options?: LangOptions): Span[];
    /** The completions at `offset`, in UTF-16 code units. */
    complete(source: string, offset: number, options?: LangOptions): Completion[];
    /** Replaces each diagram block under `scope` (default `document`) with an image of it. */
    renderAll(scope?: ParentNode | null, options?: StyleOptions): RenderedAll;
  }

  type Lang =
    | "detect"
    | "mermaid"
    | "plantuml"
    | "puml"
    | "dot"
    | "graphviz"
    | "latex"
    | "tex"
    | "visio"
    | "vsdx";

  type Theme = "light" | "dark";

  interface LangOptions {
    /** Default `detect`, from the source's header. */
    lang?: Lang;
  }

  interface StyleOptions {
    /** Default `light`. */
    theme?: Theme;
    /** A CSS color to draw on, such as `transparent`, instead of the theme's or the diagram's. */
    background?: string;
    /** A font family to name in the SVG's text. */
    font?: string;
    /** The SVG's text size in pixels, 4 to 200. */
    fontSize?: number;
  }

  interface RenderOptions extends LangOptions, StyleOptions {
    /** Default `svg`. */
    format?: "svg" | "ascii" | "text";
    /** The page of a Visio drawing, from 0. */
    page?: number;
  }

  type Drawing<Output> = Drawn<Output> | NotDrawn;

  interface Drawn<Output> {
    ok: true;
    output: Output;
    error: null;
    diagnostics: Diagnostic[];
    /** The page count of a Visio drawing; 1 for any other source. */
    pages: number;
  }

  interface NotDrawn {
    ok: false;
    output: null;
    error: string;
    diagnostics: Diagnostic[];
    /** 0 for a source that could not be read. */
    pages: number;
  }

  interface Diagnostic {
    severity: "error" | "warning";
    /** From 1. */
    line: number;
    /** From 1, in UTF-16 code units. */
    column: number;
    message: string;
  }

  interface Span {
    start: number;
    end: number;
    class:
      | "keyword"
      | "comment"
      | "meta"
      | "string"
      | "number"
      | "operator"
      | "punctuation"
      | "name"
      | "attribute";
  }

  interface Completion {
    label: string;
    kind:
      | "header"
      | "keyword"
      | "name"
      | "shape"
      | "class"
      | "theme"
      | "attribute"
      | "value"
      | "color"
      | "directive"
      | "function"
      | "command";
    detail: string | null;
    /** `start..end` is the text `label` replaces, in UTF-16 code units. */
    start: number;
    end: number;
  }

  interface RenderedAll {
    drawn: number;
    failed: { element: Element; error: string }[];
  }
}
