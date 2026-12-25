// The shelf of the visitor's documents: they are added, indexed and removed without leaving the page.

import { type Document, forget, keep, kept, readFile } from "./documents.ts";
import { h } from "./dom.ts";
import { bring } from "./engine.ts";
import type { About } from "./protocol.ts";
import { time, words } from "./words.ts";

export class Own {
  /** Their index, when there are any. */
  about: About | null = null;
  #documents: Document[] = [];
  #status = "";
  #changed: (removed: boolean) => Promise<void>;

  constructor(changed: (removed: boolean) => Promise<void>) {
    this.#changed = changed;
  }

  async load(): Promise<void> {
    this.#documents = await kept();
    if (this.#documents.length) await this.#index();
  }

  shelf(): Node[] {
    const input = h("input", { type: "file", multiple: true, accept: ".txt,.md,.markdown,text/plain,text/markdown", id: "files" });
    input.addEventListener("change", () => void this.#add([...input.files!]));
    const items = this.#documents.map(({ title }) =>
      h("li", {}, title, " ", h("button", { type: "button", className: "link", onclick: () => void this.#remove(title), aria: { label: words.removeDocument(title) } }, words.remove)),
    );
    return [
      h(
        "div",
        { className: "mine" },
        h("label", { className: "button" }, words.addDocuments, input),
        h("p", { className: "hint" }, words.documentsHere),
        items.length > 0 && h("ul", {}, ...items),
        h("p", { className: "hint", aria: { role: "status" } }, this.#status),
      ),
    ];
  }

  async #index(): Promise<void> {
    const start = performance.now();
    const count = this.#documents.length;
    this.about = count ? await bring(this.#documents) : null;
    this.#status = this.about ? words.indexed(count, this.about.docs, time(performance.now() - start)) : "";
  }

  async #add(files: File[]): Promise<void> {
    this.#status = words.indexing;
    await this.#changed(false);
    const refused: string[] = [];
    for (const file of files) {
      const read = await readFile(file);
      if (!read) {
        refused.push(words.notText(file.name));
        continue;
      }
      this.#documents = [...this.#documents.filter((d) => d.title !== read.title), read];
      await keep(read);
    }
    await this.#index();
    this.#status = [...refused, this.#status].join(" ");
    await this.#changed(false);
  }

  async #remove(title: string): Promise<void> {
    this.#documents = this.#documents.filter((d) => d.title !== title);
    await forget(title);
    await this.#index();
    await this.#changed(true);
  }
}
