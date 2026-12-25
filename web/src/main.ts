// Ties the page together: the address holds the state, and everything shown follows from it.

import "./style.css";
import { $, h } from "./dom.ts";
import { type Document, forget, keep, kept, readFile } from "./documents.ts";
import { Failure, article, bring, find, labels, outline, onEdition, ready, search } from "./engine.ts";
import { Note } from "./note.ts";
import type { About, Answer, Article, Cost, Heading, Shelf } from "./protocol.ts";
import { contents, reading, shelf as shelfOfCodes } from "./reading.ts";
import { hints, results } from "./results.ts";
import { Strip } from "./strip.ts";
import { day, language, size, switchLanguage, time, words } from "./words.ts";

const FIRST = 10;

/** What the address says after its #. */
interface State {
  typed: string;
  /** Position of the code searched. */
  code: number | null;
  mine: boolean;
  /** Code and number of the article open. The number of a passage in the visitor's documents. */
  at: { code: number; num: string } | null;
  /** Code whose contents are shown. */
  contents: number | null;
}

let about: About;
let mine: About | null = null;
let documents: Document[] = [];
let strip: Strip;
let note: Note;
let state: State;
/** Article open and its position in the index. */
let opened: { doc: number; article: Article } | null = null;
/** Counts what the reading pane was asked to show, to drop answers that come too late. */
let turn = 0;
let count = FIRST;
let session = 0;
let shown: { answer: Answer; cost: Cost } | null = null;

const typed = $<HTMLInputElement>("typed");
const code = $<HTMLSelectElement>("code");
const found = $("results");
const read = $("reading");

const current = (): About => (state.mine && mine ? mine : about);
const shelf = (): Shelf => (state.mine && mine ? "mine" : "law");

function parse(hash: string): State {
  const given = new URLSearchParams(hash.replace(/^#/, ""));
  const named = (name: string) => {
    const at = about.codes.findIndex((c) => c.id === given.get(name));
    return at < 0 ? null : at;
  };
  const isMine = given.has("d");
  const [where, num] = (given.get("a") ?? "").split("/");
  const at = isMine ? (num ? Number(where) : -1) : about.codes.findIndex((c) => c.id === where);
  return {
    typed: given.get("q") ?? "",
    code: named("c"),
    mine: isMine,
    at: num && at >= 0 ? { code: at, num } : null,
    contents: named("s"),
  };
}

function address(state: State): string {
  const parts = new URLSearchParams();
  if (state.typed) parts.set("q", state.typed);
  if (state.mine) parts.set("d", "");
  else if (state.code !== null) parts.set("c", about.codes[state.code]!.id);
  if (state.at) parts.set("a", `${state.mine ? state.at.code : about.codes[state.at.code]!.id}/${state.at.num}`);
  if (state.contents !== null) parts.set("s", about.codes[state.contents]!.id);
  return `#${parts}`;
}

/** A new entry in the history, or a correction of this one while someone types. */
function go(change: Partial<State>, replace = false): void {
  state = { ...state, ...change };
  history[replace ? "replaceState" : "pushState"](null, "", address(state));
}

function spend(cost: Cost): void {
  for (const round of cost.rounds) session += round.bytes;
}

function sorry(error: unknown, retry: () => void): Node[] {
  const offline = error instanceof Failure && error.reason === "offline";
  return [h("p", { className: "nothing", aria: { role: "alert" } }, offline ? words.offline : words.broken), h("button", { type: "button", onclick: retry }, words.retry)];
}

const actions = {
  get about() {
    return current();
  },
  href: (heading: Heading) => address({ ...state, at: { code: heading.code, num: heading.num }, contents: null }),
  open: (heading: Heading) => {
    go({ at: { code: heading.code, num: heading.num }, contents: null });
    void show(heading.doc, true);
  },
  search: (text: string) => {
    typed.value = text;
    go({ typed: text });
    void look();
    typed.focus();
  },
  everywhere: () => {
    go({ code: null });
    settle();
    void look();
  },
  more: () => {
    count += FIRST;
    void look(true);
  },
};

function list(): void {
  if (!shown) return;
  const wasOpen = found.querySelector<HTMLDetailsElement>("details.cost")?.open;
  found.replaceChildren(...results(shown.answer, shown.cost, opened?.doc ?? null, count, state.mine ? null : state.code, session, actions));
  if (wasOpen) found.querySelector<HTMLDetailsElement>("details.cost")!.open = true;
}

/** Search what the address says. */
async function look(more = false): Promise<void> {
  if (!more) count = FIRST;
  const text = state.typed;
  if (!text.trim()) {
    shown = null;
    strip.show(current(), "");
    found.replaceChildren(...(state.mine ? shelfOfMine() : hints(actions)));
    return;
  }
  found.setAttribute("aria-busy", "true");
  const late = setTimeout(() => shown || found.replaceChildren(h("p", { className: "hint" }, words.searching)), 250);
  try {
    const answered = await search(shelf(), text, count, state.mine ? null : state.code);
    if (!answered) return;
    spend(answered.cost);
    shown = answered;
    const { answer } = answered;
    if (answer.empty && !answer.named) {
      shown = null;
      found.replaceChildren(h("p", { className: "nothing" }, words.noWord));
    } else {
      const at = more ? found.querySelectorAll("li").length : -1;
      list();
      if (more) found.querySelectorAll<HTMLElement>("li a")[at]?.focus({ preventScroll: true });
    }
    strip.show(current(), answer.windows);
    if (state.mine) found.prepend(...shelfOfMine());
  } catch (error) {
    shown = null;
    found.replaceChildren(...sorry(error, () => void look(more)));
  } finally {
    clearTimeout(late);
    found.removeAttribute("aria-busy");
  }
}

/** Read an article, whose position is known or to be found from its number. */
async function show(doc: number | null, move: boolean): Promise<void> {
  const at = state.at!;
  const asked = ++turn;
  pane("reading");
  read.setAttribute("aria-busy", "true");
  const late = setTimeout(() => read.replaceChildren(h("p", { className: "hint" }, words.loading)), 400);
  try {
    if (doc === null) {
      doc = state.mine ? (mine?.codes[at.code]?.first ?? 0) + Number(at.num) - 1 : ((await find(at.code, at.num))?.doc ?? null);
    }
    if (doc === null) {
      read.replaceChildren(h("p", { className: "nothing" }, words.gone));
      return;
    }
    const answered = await article(shelf(), doc, state.typed);
    if (asked !== turn || !answered.article) return;
    spend(answered.cost);
    opened = { doc, article: answered.article };
    read.replaceChildren(...reading(answered.article, {
      about: current(),
      mine: state.mine,
      open: (to) => void follow(to),
      cite: (from, quote) => {
        note.add(from, current().codes[from.code]!.title, state.mine, quote);
        if (innerWidth >= 1180) toggleNote(true);
      },
      contents: (of) => showContents(of),
      labels: (docs) => labels(shelf(), docs),
      back: () => pane("results", true),
    }));
    document.title = `${state.mine ? words.passage(at.num) : words.art(at.num)}, ${current().codes[at.code]!.title}`;
    // The article wanted is the one marked in the list and on the band.
    for (const link of found.querySelectorAll<HTMLElement>("li a")) {
      if (Number(link.dataset.doc) === doc) link.setAttribute("aria-current", "true");
      else link.removeAttribute("aria-current");
    }
    strip.mark(state.mine ? null : state.code, doc);
    if (move) {
      scrollTo({ top: 0 });
      read.scrollTop = 0;
      if (document.body.dataset.narrow) read.querySelector<HTMLElement>("h2")?.focus({ preventScroll: true });
    }
  } catch (error) {
    read.replaceChildren(...sorry(error, () => void show(doc, move)));
  } finally {
    clearTimeout(late);
    read.removeAttribute("aria-busy");
  }
}

/** Open an article known by its position only: its number has to be read first. */
async function follow(doc: number): Promise<void> {
  try {
    const [heading] = await labels(shelf(), [doc]);
    if (heading) actions.open(heading);
  } catch (error) {
    read.replaceChildren(...sorry(error, () => void follow(doc)));
  }
}

async function showContents(of: number, push = true): Promise<void> {
  if (push) go({ contents: of });
  const asked = ++turn;
  pane("reading");
  read.replaceChildren(h("p", { className: "hint" }, words.loading));
  try {
    const { at, mine } = state;
    const doc = at?.code === of && !mine ? (opened?.doc ?? (await find(of, at.num))?.doc ?? null) : null;
    const close = () => {
      go({ contents: null });
      follows();
    };
    const headings = await outline(of);
    if (asked !== turn) return;
    read.replaceChildren(...contents(of, headings, doc, about, (to) => void follow(to), close));
    read.querySelector("[aria-current]")?.scrollIntoView({ block: "center" });
  } catch (error) {
    read.replaceChildren(...sorry(error, () => void showContents(of, false)));
  }
}

/** Show in the reading pane what the address says. */
function follows(): void {
  if (state.contents !== null) return void showContents(state.contents, false);
  if (state.at) return void show(null, true);
  opened = null;
  document.title = words.title;
  strip.mark(state.mine ? null : state.code, null);
  const href = (of: number) => address({ ...state, contents: of });
  read.replaceChildren(...(state.mine ? [h("h2", {}, words.myDocuments), h("p", { className: "how" }, words.documentsHow)] : shelfOfCodes(about, size(about.areas[3]), href)));
  pane("results");
}

/** Where each pane was left, when they share the page's scroll. */
const left: Record<string, number> = {};

/** On a narrow screen one pane shows at a time. */
function pane(name: "results" | "reading" | "note", focus = false): void {
  const { pane: before, narrow } = document.body.dataset;
  if (before) left[before] = scrollY;
  document.body.dataset.pane = name;
  if (narrow && before !== name) scrollTo({ top: left[name] ?? 0 });
  if (focus) $(name).focus({ preventScroll: true });
}

function toggleNote(open: boolean): void {
  $("note").hidden = !open;
  $("note-button").setAttribute("aria-expanded", `${open}`);
  if (open) pane("note");
  else pane(state.at || state.contents !== null ? "reading" : "results");
}

/** The search field and the list of codes, from the address. */
function settle(): void {
  if (typed.value !== state.typed) typed.value = state.typed;
  code.value = state.mine ? "mine" : `${state.code ?? ""}`;
  strip.mark(state.mine ? null : state.code, opened?.doc ?? null);
}

function choices(): void {
  const options = about.codes.map((c, i) => h("option", { value: `${i}`, lang: "fr" }, c.title));
  code.replaceChildren(h("option", { value: "" }, words.allCodes), h("option", { value: "mine" }, words.myDocuments), h("hr"), ...options);
}

let indexing = "";

function shelfOfMine(): Node[] {
  const input = h("input", { type: "file", multiple: true, accept: ".txt,.md,.markdown,text/plain,text/markdown", id: "files" });
  input.addEventListener("change", () => void add([...input.files!]));
  const items = documents.map(({ title }) =>
    h("li", {}, title, " ", h("button", { type: "button", className: "link", onclick: () => void remove(title), aria: { label: words.removeDocument(title) } }, words.remove)),
  );
  return [
    h(
      "div",
      { className: "mine" },
      h("label", { className: "button" }, words.addDocuments, input),
      h("p", { className: "hint" }, words.documentsHere),
      items.length > 0 && h("ul", {}, ...items),
      h("p", { className: "hint", aria: { role: "status" } }, indexing),
    ),
  ];
}

async function reindex(): Promise<void> {
  const start = performance.now();
  mine = documents.length ? await bring(documents) : null;
  indexing = mine ? words.indexed(documents.length, mine.docs, time(performance.now() - start)) : "";
}

async function add(files: File[]): Promise<void> {
  indexing = words.indexing;
  await look();
  const refused: string[] = [];
  for (const file of files) {
    const read = await readFile(file);
    if (!read) {
      refused.push(words.notText(file.name));
      continue;
    }
    documents = [...documents.filter((d) => d.title !== read.title), read];
    await keep(read);
  }
  await reindex();
  indexing = [...refused, indexing].join(" ");
  await look();
}

async function remove(title: string): Promise<void> {
  documents = documents.filter((d) => d.title !== title);
  await forget(title);
  await reindex();
  if (state.at) go({ at: null });
  follows();
  await look();
}

/** Arrows go through the results from the search field, Enter opens. */
function keys(event: KeyboardEvent): void {
  const target = event.target as HTMLElement;
  const links = [...found.querySelectorAll<HTMLElement>("ol a")];
  const at = links.indexOf(target);
  if (event.key === "/" && !/^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName)) {
    event.preventDefault();
    typed.select();
  } else if (event.key === "ArrowDown" && (target === typed || at >= 0)) {
    event.preventDefault();
    links[at + 1]?.focus();
  } else if (event.key === "ArrowUp" && at >= 0) {
    event.preventDefault();
    (links[at - 1] ?? typed).focus();
  } else if (event.key === "Escape" && !$("note").hidden) {
    toggleNote(false);
    $("note-button").focus();
  } else if (event.key === "Escape" && at >= 0) {
    typed.select();
  }
}

function frame(): void {
  document.documentElement.lang = language;
  document.title = words.title;
  typed.placeholder = words.placeholder;
  typed.setAttribute("aria-label", words.search);
  code.setAttribute("aria-label", words.codeFilter);
  $("language").textContent = words.language;
  $("language").lang = language === "fr" ? "en" : "fr";
  $("language").addEventListener("click", switchLanguage);
  $("band").setAttribute("aria-label", words.strip);
  $("note-button").textContent = words.note;
  const narrow = matchMedia("(max-width: 899px)");
  const adapt = () => (narrow.matches ? (document.body.dataset.narrow = "1") : delete document.body.dataset.narrow);
  narrow.addEventListener("change", adapt);
  adapt();
}

async function start(): Promise<void> {
  frame();
  found.replaceChildren(h("p", { className: "hint" }, words.loading));
  try {
    const first = await ready;
    about = first.about;
    session = first.bytes;
  } catch (error) {
    found.replaceChildren(...sorry(error, () => location.reload()));
    addEventListener("online", () => location.reload());
    return;
  }
  strip = new Strip(
    $<HTMLCanvasElement>("band"),
    $("names"),
    $("pointed"),
    about,
    (picked) => {
      if (state.mine) return;
      go({ code: state.code === picked ? null : picked });
      settle();
      void look();
    },
  );
  note = new Note($("note"), {
    get about() {
      return about;
    },
    find,
    open: (doc) => {
      if (state.mine) go({ mine: false, at: null }, true);
      void follow(doc);
    },
    changed: (citations) => ($("note-button").textContent = citations ? `${words.note} (${citations})` : words.note),
  });
  $("foot").replaceChildren(
    h("p", {}, words.readOn(day(about.day)), " ", words.notOfficial),
    h("p", {}, h("a", { href: "https://github.com/Imtoocompedidiv/repere" }, words.source)),
  );
  choices();

  state = parse(location.hash);
  documents = await kept();
  if (documents.length) await reindex();
  settle();
  follows();
  void look();
  onEdition((next) => {
    about = next;
    choices();
    state = parse(location.hash);
    settle();
    follows();
    void look();
  });

  let pause: ReturnType<typeof setTimeout> | undefined;
  typed.addEventListener("input", () => {
    clearTimeout(pause);
    // While typing, only the words change: the article read stays.
    pause = setTimeout(() => {
      go({ typed: typed.value }, true);
      void look();
    }, 120);
  });
  $("search").addEventListener("submit", (event) => {
    event.preventDefault();
    clearTimeout(pause);
    if (state.typed !== typed.value) {
      go({ typed: typed.value });
      void look();
    }
    // On a narrow screen the list has to be seen first, unless the words name one article.
    const best = shown && (shown.answer.first[0] ?? shown.answer.hits[0]);
    if (best && (shown!.answer.named === 1 || !document.body.dataset.narrow)) actions.open(best);
    else typed.blur();
  });
  code.addEventListener("change", () => {
    const wasMine = state.mine;
    go({ code: /^\d/.test(code.value) ? Number(code.value) : null, mine: code.value === "mine" });
    if (wasMine !== state.mine) {
      go({ at: null, contents: null }, true);
      follows();
    }
    settle();
    void look();
  });
  $("note-button").addEventListener("click", () => {
    toggleNote($("note").hidden === true);
    if (!$("note").hidden) $("note").focus({ preventScroll: true });
  });
  $("note-button").setAttribute("aria-expanded", "false");
  addEventListener("keydown", keys);
  addEventListener("popstate", () => {
    const before = state;
    state = parse(location.hash);
    settle();
    if (before.typed !== state.typed || before.code !== state.code || before.mine !== state.mine) void look();
    follows();
  });
  addEventListener("online", () => shown || void look());
}

void start();
