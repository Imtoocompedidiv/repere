// The article being read: where it stands, its text, what it cites and what cites it.

import { h } from "./dom.ts";
import type { About, Article, Heading, Outline, Run } from "./protocol.ts";
import { runs } from "./results.ts";
import { day, words } from "./words.ts";

export interface ReadingActions {
  about: About;
  /** Documents of the visitor have no version and no official page. */
  mine: boolean;
  open(doc: number): void;
  cite(article: Article, quote: string): void;
  contents(code: number): void;
  labels(docs: number[]): Promise<Heading[]>;
  back(): void;
}

const UNKNOWN = "2222-02-22";
/** Citing articles named at once. */
const SOME = 12;

export function official(id: number): string {
  return `https://www.legifrance.gouv.fr/codes/article_lc/LEGIARTI${`${id}`.padStart(12, "0")}`;
}

function validity(article: Article): string {
  const until = article.until && (article.until === UNKNOWN ? words.untilUnknown : words.until(day(article.until)));
  return `${words.since(day(article.from))}${until ? `, ${until}` : ""}`;
}

/** Paragraphs, and rows gathered into tables. */
function body(article: Article, link: (to: number, text: string) => Node): HTMLElement {
  const text = h("div", { className: "text", lang: "fr" });
  let table: HTMLTableElement | null = null;
  for (const block of article.text) {
    if (Array.isArray(block)) {
      table = null;
      text.append(h("p", {}, ...runs(block, link)));
      continue;
    }
    if (!table) {
      table = h("table");
      text.append(h("div", { className: "wide", tabIndex: 0 }, table));
    }
    table.append(h("tr", {}, ...block.row.map((cell: Run[]) => h("td", {}, ...runs(cell, link)))));
  }
  return text;
}

export function reading(article: Article, actions: ReadingActions): Node[] {
  const { about, mine } = actions;
  const code = about.codes[article.code]!;
  const link = (to: number, text: string) => h("button", { type: "button", className: "link", onclick: () => actions.open(to) }, text);
  const text = body(article, link);

  const all = mine ? words.citePassage : words.cite;
  const cite = h("button", { type: "button", className: "cite" }, all);
  // Pressing the button must not undo the selection it is about.
  cite.addEventListener("mousedown", (event) => event.preventDefault());
  cite.addEventListener("click", () => actions.cite(article, selected(text) || whole(text)));
  const watch = () => {
    if (!cite.isConnected) return document.removeEventListener("selectionchange", watch);
    cite.textContent = selected(text) ? words.citeSelection : all;
  };
  setTimeout(() => document.addEventListener("selectionchange", watch));

  const move = (doc: number | null, label: string, arrow: string) =>
    h("button", { type: "button", disabled: doc === null, title: label, onclick: () => actions.open(doc!), aria: { label } }, arrow);
  const path = h("ol", { className: "path", lang: "fr" }, h("li", {}, code.title), ...article.path.map((heading) => h("li", {}, heading)));

  return [
    h(
      "div",
      { className: "tools" },
      h("button", { type: "button", className: "back", onclick: actions.back }, words.backToResults),
      move(article.before, words.previous, "←"),
      move(article.after, words.next, "→"),
      !mine && h("button", { type: "button", onclick: () => actions.contents(article.code) }, words.contents),
      cite,
    ),
    path,
    h("h2", { tabIndex: -1 }, mine ? words.passage(article.num) : words.art(article.num)),
    !mine && h("p", { className: "version" }, validity(article), ". ", h("a", { href: official(article.id), rel: "external" }, words.official)),
    text,
    article.note && h("div", { className: "nota", lang: "fr" }, h("h3", {}, words.notes), ...article.note.split("\n").map((line) => h("p", {}, line))),
    article.cited.length > 0 && citing(article.cited, actions),
  ].filter((node): node is HTMLElement => !!node);
}

/** Who cites it. Their numbers are only looked up when someone wants to know. */
function citing(cited: number[], actions: ReadingActions): HTMLElement {
  const list = h("ul");
  const more = h("button", { type: "button", className: "more", hidden: true });
  let shown = 0;
  const show = async () => {
    const some = cited.slice(shown, (shown += SOME));
    more.hidden = true;
    for (const heading of await actions.labels(some)) {
      const title = actions.about.codes[heading.code]!.title;
      list.append(h("li", {}, h("button", { type: "button", className: "link", onclick: () => actions.open(heading.doc) }, heading.num), ` ${title}`));
    }
    more.hidden = shown >= cited.length;
    more.textContent = words.showMore(Math.min(SOME, cited.length - shown));
  };
  more.addEventListener("click", show);
  const details = h("details", { className: "citing" }, h("summary", {}, words.citedBy(cited.length)), list, more);
  details.addEventListener("toggle", () => details.open && !shown && show());
  return details;
}

function selected(within: HTMLElement): string {
  const selection = getSelection();
  if (!selection?.rangeCount || selection.isCollapsed || !within.contains(selection.getRangeAt(0).commonAncestorContainer)) return "";
  return tidy(selection.toString());
}

function whole(text: HTMLElement): string {
  const blocks = [...text.querySelectorAll("p, tr")];
  return tidy(blocks.map((b) => (b.tagName === "P" ? b.textContent : [...b.children].map((c) => (c as HTMLElement).innerText.replace(/\n/g, " ")).join(" | "))).join("\n"));
}

const tidy = (text: string) => text.replace(/[^\S\n]+/g, " ").replace(/ ?\n\s*/g, "\n").trim();

/** The headings of a code, folded under one another. */
export function contents(code: number, outline: Outline, current: number | null, about: About, open: (doc: number) => void, close: () => void): Node[] {
  const root = h("ul");
  const stack = [{ depth: -1, list: root }];
  outline.forEach(([depth, title, first], i) => {
    while (stack.at(-1)!.depth >= depth) stack.pop();
    const next = outline.slice(i + 1).find(([d]) => d <= depth);
    const end = next ? next[2] : (about.codes[code + 1]?.first ?? about.docs);
    const holds = (from: number, to: number) => current !== null && from <= current && current < to;
    const leaf = (to: number) =>
      h("li", { aria: { current: holds(first, to) ? "true" : null } }, h("button", { type: "button", className: "link", onclick: () => open(first) }, title));
    const child = outline[i + 1];
    if (!child || child[0] <= depth) {
      stack.at(-1)!.list.append(leaf(end));
      return;
    }
    // Articles may stand right under a heading, before those it contains.
    const list = h("ul", {}, child[2] > first && leaf(child[2]));
    stack.at(-1)!.list.append(h("li", {}, h("details", { open: holds(first, end) }, h("summary", {}, title), list)));
    stack.push({ depth, list });
  });
  return [
    h("div", { className: "tools" }, h("button", { type: "button", onclick: close }, words.backToResults)),
    h("h2", { lang: "fr" }, about.codes[code]!.title),
    h("div", { className: "outline", lang: "fr" }, root),
  ];
}

/** What stands in the reading pane before an article is open: all the codes. */
export function shelf(about: About, size: string, href: (code: number) => string): Node[] {
  const items = about.codes.map((code, i) => {
    const count = (about.codes[i + 1]?.first ?? about.docs) - code.first;
    return h("li", {}, h("a", { href: href(i), lang: "fr" }, code.title), " ", h("span", {}, words.articles(count)));
  });
  return [h("h2", {}, words.codesInForce(about.codes.length, day(about.day))), h("p", { className: "how" }, words.howItWorks(size)), h("ul", { className: "shelf" }, ...items)];
}
