// The note: passages gathered from articles, each with its reference, version and link.

import { $, h } from "./dom.ts";
import type { About, Article, Heading } from "./protocol.ts";
import { official } from "./reading.ts";
import { day, words } from "./words.ts";

interface Citation {
  /** Title of the code or of the document. */
  source: string;
  num: string;
  /** Version at Légifrance, absent for the visitor's documents. */
  id?: number;
  from?: string;
  quote: string;
  comment: string;
}

interface Saved {
  title: string;
  citations: Citation[];
}

const KEY = "repere-note";

function saved(): Saved {
  try {
    const note = JSON.parse(localStorage.getItem(KEY) ?? "") as Saved;
    if (Array.isArray(note.citations)) return note;
  } catch {
    // Nothing saved, or nothing that can be read.
  }
  return { title: "", citations: [] };
}

export interface NoteActions {
  about: About;
  find(code: number, num: string): Promise<Heading | null>;
  open(doc: number): void;
  /** The number of citations has changed. */
  changed(count: number): void;
}

export class Note {
  #note = saved();
  #actions: NoteActions;
  #element: HTMLElement;

  constructor(element: HTMLElement, actions: NoteActions) {
    this.#element = element;
    this.#actions = actions;
    this.#render();
  }

  add(article: Article, source: string, mine: boolean, quote: string): void {
    const version = mine ? {} : { id: article.id, from: article.from };
    this.#note.citations.push({ source, num: article.num, ...version, quote, comment: "" });
    this.#changed();
  }

  #save(): void {
    try {
      localStorage.setItem(KEY, JSON.stringify(this.#note));
    } catch {
      // Storage is full or refused: the note lives as long as the page.
    }
  }

  #changed(focus?: string): void {
    this.#save();
    this.#render();
    if (focus) this.#element.querySelector<HTMLElement>(focus)?.focus();
  }

  #move(at: number, by: number): void {
    const { citations } = this.#note;
    const [moved] = citations.splice(at, 1);
    citations.splice(at + by, 0, moved!);
    this.#changed(`li:nth-child(${at + by + 1}) button:not(:disabled)`);
  }

  #render(): void {
    const { citations, title } = this.#note;
    this.#actions.changed(citations.length);
    const heading = h("input", { type: "text", value: title, placeholder: words.untitled, aria: { label: words.noteTitle } });
    heading.addEventListener("input", () => {
      this.#note.title = heading.value;
      this.#save();
    });
    const head = [h("h2", {}, words.note), h("button", { type: "button", className: "close", onclick: () => ($("note-button") as HTMLButtonElement).click() }, words.close)];
    if (!citations.length) return this.#element.replaceChildren(h("div", { className: "tools" }, ...head), h("p", { className: "hint" }, words.emptyNote));

    const copy = h("button", { type: "button" }, words.copy);
    copy.addEventListener("click", async () => {
      await navigator.clipboard.writeText(this.markdown());
      copy.textContent = words.copied;
      setTimeout(() => (copy.textContent = words.copy), 2000);
    });
    const download = h("button", { type: "button" }, words.download);
    download.addEventListener("click", () => {
      const href = URL.createObjectURL(new Blob([this.markdown()], { type: "text/markdown" }));
      h("a", { href, download: `${(this.#note.title || words.untitled).replace(/[^\p{L}\p{N} ’'-]/gu, "")}.md` }).click();
      setTimeout(() => URL.revokeObjectURL(href), 1000);
    });
    const clear = h("button", { type: "button" }, words.clear);
    clear.addEventListener("click", () => {
      if (clear.textContent === words.clear) {
        clear.textContent = words.clearSure;
        return;
      }
      this.#note = { title: "", citations: [] };
      this.#changed(".close");
    });
    this.#element.replaceChildren(
      h("div", { className: "tools" }, ...head),
      heading,
      h("ol", {}, ...citations.map((citation, at) => this.#item(citation, at))),
      h("div", { className: "tools" }, copy, download, clear),
    );
  }

  #item(citation: Citation, at: number): HTMLElement {
    const comment = h("textarea", { value: citation.comment, rows: 2, placeholder: words.comment, aria: { label: `${words.comment}, ${reference(citation)}` } });
    comment.addEventListener("input", () => {
      citation.comment = comment.value;
      this.#save();
    });
    const status = h("p", { className: "status" });
    const small = (label: string, off: boolean, act: () => void) =>
      h("button", { type: "button", disabled: off, onclick: act, aria: { label: `${label}, ${reference(citation)}` } }, label);
    const remove = () => {
      this.#note.citations.splice(at, 1);
      this.#changed(".close");
    };
    const item = h(
      "li",
      {},
      h("p", { className: "reference" }, h("strong", {}, reference(citation)), citation.from ? `, ${words.version(day(citation.from))}` : ""),
      h("blockquote", { lang: "fr" }, ...citation.quote.split("\n").map((line) => h("p", {}, line))),
      status,
      comment,
      h(
        "div",
        { className: "tools" },
        small(words.up, at === 0, () => this.#move(at, -1)),
        small(words.down, at === this.#note.citations.length - 1, () => this.#move(at, 1)),
        small(words.remove, false, remove),
      ),
    );
    if (citation.id) void this.#check(citation, status);
    return item;
  }

  /** A note may be older than the index: say so when its article has changed since. */
  async #check(citation: Citation, status: HTMLElement): Promise<void> {
    const { about, find, open } = this.#actions;
    const code = about.codes.findIndex((c) => c.title === citation.source);
    const now = code < 0 ? null : await find(code, citation.num).catch(() => undefined);
    if (now === undefined) return;
    if (now) status.append(h("button", { type: "button", className: "link", onclick: () => open(now.doc) }, words.open), " ");
    if (!now) status.append(words.gone);
    else if (now.id !== citation.id) status.append(words.newer);
    status.classList.toggle("dated", now?.id !== citation.id);
  }

  markdown(): string {
    const { title, citations } = this.#note;
    const parts = citations.map((citation) => {
      const quote = plain(citation.quote).split("\n").map((line) => `> ${line}`).join("\n>\n");
      const version = citation.from ? `, ${words.version(day(citation.from))}` : "";
      const link = citation.id ? `\n${official(citation.id)}` : "";
      const title = plain(reference(citation));
      return [`## ${title}`, quote, `${title}${version}.${link}`, citation.comment.trim()].filter(Boolean).join("\n\n");
    });
    return [`# ${title || words.untitled}`, ...parts, `${words.readOn(day(this.#actions.about.day))} ${words.notOfficial}`].join("\n\n") + "\n";
  }
}

/** The law has "R.* 121-2" and the like, which Markdown would take for emphasis. */
const plain = (text: string) => text.replace(/[\\`*_<>[\]]/g, "\\$&");

function reference({ source, num, id }: Citation): string {
  return id ? `${words.art(num)}, ${source}` : `${source}, ${words.passage(num)}`;
}
