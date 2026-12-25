// The band under the search field: every article of every code from left to right, 128 to a bar.
// The height of a bar is the best score one of its articles could have. Yellow bars were read to
// answer, blue ones were passed over because they could not beat what had been found.

import type { About } from "./protocol.ts";

const DARK = "#1c2842";
const SHELF = "#33456b";
const QUIET = "#28365a";
const READ = "#ffd629";
const PASSED = "#7f95c4";
const WINDOW = 128;
/** A few documents of the visitor make very few bars. */
const WIDEST = 16;
/** Room for the names of the codes. */
const HEAD = 18;

export class Strip {
  #canvas: HTMLCanvasElement;
  #labels: HTMLElement;
  #about: About;
  #windows = "";
  #code: number | null = null;
  #doc: number | null = null;

  constructor(canvas: HTMLCanvasElement, labels: HTMLElement, pointed: HTMLElement, about: About, pick: (code: number) => void) {
    this.#canvas = canvas;
    this.#labels = labels;
    this.#about = about;
    canvas.addEventListener("click", (e) => pick(this.#codeAt(e.offsetX)));
    canvas.addEventListener("pointermove", (e) => (pointed.textContent = this.#about.codes[this.#codeAt(e.offsetX)]!.title));
    canvas.addEventListener("pointerleave", () => (pointed.textContent = ""));
    new ResizeObserver(() => this.#draw()).observe(canvas);
  }

  show(about: About, windows: string): void {
    [this.#about, this.#windows] = [about, windows];
    this.#draw();
  }

  /** The code searched and the article open. */
  mark(code: number | null, doc: number | null): void {
    [this.#code, this.#doc] = [code, doc];
    this.#draw();
  }

  #codeAt(x: number): number {
    const doc = (x / this.#canvas.clientWidth) * this.#about.docs;
    return Math.max(0, this.#about.codes.findLastIndex((c) => c.first <= doc));
  }

  #draw(): void {
    const { clientWidth: width, clientHeight: height } = this.#canvas;
    if (!width) return;
    const ratio = devicePixelRatio;
    this.#canvas.width = width * ratio;
    this.#canvas.height = height * ratio;
    const context = this.#canvas.getContext("2d")!;
    context.scale(ratio, ratio);
    context.fillStyle = DARK;
    context.fillRect(0, 0, width, height);
    const { codes, docs } = this.#about;
    const x = (doc: number) => (doc / docs) * width;
    const edges = [...codes.map((c) => c.first), docs];
    codes.forEach((code, i) => {
      const [from, to] = [x(code.first), x(edges[i + 1]!)];
      context.fillStyle = this.#code === null || this.#code === i ? SHELF : QUIET;
      context.fillRect(from, 0, Math.max(0.5, to - from - (to - from > 3 ? 1 : 0)), height);
    });
    const step = x(WINDOW);
    for (let w = 0; w < this.#windows.length; w++) {
      const letter = this.#windows.charCodeAt(w);
      const read = letter < 97;
      const best = (letter - (read ? 65 : 97)) / 25;
      if (!best) continue;
      const tall = Math.max(1, best * (height - HEAD - 2));
      context.fillStyle = read ? READ : PASSED;
      context.fillRect(x(w * WINDOW), height - tall, Math.min(WIDEST, Math.max(1, step - (step > 3 ? 0.6 : 0))), tall);
    }
    if (this.#doc !== null) {
      const at = Math.round(x(this.#doc));
      context.fillStyle = "#ffffff";
      context.fillRect(at - 1, 0, 2, height);
      context.beginPath();
      context.moveTo(at - 6, 0);
      context.lineTo(at + 6, 0);
      context.lineTo(at, 8);
      context.fill();
    }
    // Names of the codes that are wide enough to carry one.
    const names = codes.flatMap((code, i) => {
      const room = x(edges[i + 1]!) - x(code.first);
      const name = short(code.title);
      if (room < name.length * 6.6 + 8) return [];
      const label = document.createElement("span");
      label.textContent = name;
      label.style.left = `${x(code.first)}px`;
      return [label];
    });
    this.#labels.replaceChildren(...names);
  }
}

/** "Code de la santé publique" gives "santé publique". */
export function short(title: string): string {
  return title.replace(/^Code (général )?(de l'|de la |des |du |de )?/, "").replace(/^./, (c) => c.toLowerCase());
}
