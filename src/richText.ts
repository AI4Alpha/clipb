import type { CSSProperties } from "react";

export type Run = { text: string; style: CSSProperties };
type Color = [red: number, green: number, blue: number, alpha: number];

const MAX_CHARS = 240;
const LINK_COLOR = "#1a5fb4";
const WHITE: Color = [255, 255, 255, 1];
const SKIPPED = new Set(["STYLE", "SCRIPT", "TITLE", "TEMPLATE", "NOSCRIPT"]);

function parseColor(value: string): Color | null {
  const parts = /^rgba?\(([^)]+)\)$/.exec(value)?.[1].match(/[\d.]+/g);
  if (!parts || parts.length < 3) return null;
  const [red, green, blue, alpha = 1] = parts.map(Number);
  return [red, green, blue, alpha];
}

function luminance([red, green, blue]: Color) {
  const [r, g, b] = [red, green, blue].map((value) => {
    const channel = value / 255;
    return channel <= 0.04045
      ? channel / 12.92
      : ((channel + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(first: Color, second: Color) {
  const [dark, light] = [luminance(first), luminance(second)].sort(
    (a, b) => a - b,
  );
  return (light + 0.05) / (dark + 0.05);
}

/**
 * Rebuilds the source with nothing but text, structure, classes and inline styles, so that
 * markup from other apps can neither run code nor load anything.
 */
function copySafely(source: Node, target: Node) {
  for (const child of source.childNodes) {
    if (child instanceof Text) {
      target.appendChild(document.createTextNode(child.data));
    } else if (child instanceof Element && !SKIPPED.has(child.tagName)) {
      const known = /^(A|B|STRONG|I|EM|U|S|DEL|STRIKE|H[1-6]|FONT)$/;
      const inline = /^(SPAN|CODE|LABEL|SMALL|SUB|SUP|MARK)$/;
      const element = document.createElement(
        known.test(child.tagName)
          ? child.tagName
          : inline.test(child.tagName)
            ? "span"
            : "div",
      );
      const css = child.getAttribute("style");
      if (css) element.style.cssText = withoutLoads(css);
      for (const name of ["class", "color"]) {
        const value = child.getAttribute(name);
        if (value) element.setAttribute(name, value);
      }
      target.appendChild(element);
      copySafely(child, element);
    }
  }
}

/** Backslashes can spell out a hidden `url`, and nothing we read needs either. */
function withoutLoads(css: string) {
  return /\\/.test(css)
    ? ""
    : css
        .replace(/@import[^;]*;?/gi, "")
        .replace(/[\w-]+\(/g, (call) =>
          /^(rgba?|hsla?)\($/i.test(call) ? call : "blocked(",
        );
}

function styleOf(element: Element, root: Node): CSSProperties {
  const computed = getComputedStyle(element);
  const style: CSSProperties = {};
  if (Number(computed.fontWeight) >= 600) style.fontWeight = 700;
  if (computed.fontStyle !== "normal") style.fontStyle = "italic";

  let color = parseColor(computed.color);
  let background: Color | null = null;
  const lines = new Set<string>();
  // Neither property inherits, but both show through from the surrounding elements.
  for (
    let current: Element | null = element;
    current && current !== root;
    current = current.parentElement
  ) {
    const outer = getComputedStyle(current);
    for (const line of ["underline", "line-through"])
      if (outer.textDecorationLine.includes(line)) lines.add(line);
    if (current.tagName === "A") {
      lines.add("underline");
      if (!style.color) style.color = LINK_COLOR;
    }
    const fill = parseColor(outer.backgroundColor);
    if (!background && fill && fill[3] > 0.5) background = fill;
  }
  if (lines.size > 0) style.textDecorationLine = [...lines].join(" ");
  if (style.color) return style;

  // Text copied from a dark theme would vanish on our white rows.
  if (color && contrast(color, background ?? WHITE) < 2.5) {
    color = null;
    background = null;
  }
  if (color && luminance(color) > 0.02) style.color = computedColor(color);
  if (background && contrast(background, WHITE) > 1.05) {
    style.backgroundColor = computedColor(background);
    if (color) style.color = computedColor(color);
  }
  return style;
}

function computedColor([red, green, blue]: Color) {
  return `rgb(${red}, ${green}, ${blue})`;
}

/** The beginning of a document as styled pieces of text, on one line. */
export function readRuns(html: string): Run[] {
  const source = new DOMParser().parseFromString(html, "text/html");
  const host = document.createElement("div");
  host.style.display = "none";
  // The shadow root keeps the document's style sheet away from our own interface.
  const shadow = host.attachShadow({ mode: "closed" });
  const sheet = document.createElement("style");
  sheet.textContent = [...source.querySelectorAll("style")]
    .map((style) => withoutLoads(style.textContent ?? ""))
    .join("\n");
  const root = document.createElement("div");
  root.style.cssText = "all: initial";
  copySafely(source.body, root);
  shadow.append(sheet, root);
  document.body.appendChild(host);

  const runs: Run[] = [];
  try {
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    let length = 0;
    let space = true;
    let block: Element | null = null;
    while (length < MAX_CHARS && walker.nextNode()) {
      const node = walker.currentNode as Text;
      const parent = node.parentElement!;
      let text = node.data.replace(/\s+/g, " ");
      const nextBlock = parent.closest("div, h1, h2, h3, h4, h5, h6");
      if (nextBlock !== block && !space) text = ` ${text}`;
      block = nextBlock;
      text = text.replace(/^ +/, space ? "" : " ");
      if (!text) continue;
      text = text.slice(0, MAX_CHARS - length);
      runs.push({ text, style: styleOf(parent, root) });
      length += text.length;
      space = text.endsWith(" ");
    }
  } finally {
    host.remove();
  }
  return runs;
}
