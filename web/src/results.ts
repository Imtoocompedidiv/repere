// The left column: what was found, how the words were understood, and what it has cost.

import { h } from "./dom.ts";
import type { About, Answer, Cost, Heading, Hit, Run } from "./protocol.ts";
import { size, time, words } from "./words.ts";

/** Cells of tables may have several lines. */
const plain = (text: string): (Node | string)[] => text.split("\u2028").flatMap((line, i) => (i ? [h("br"), line] : [line]));

export function runs(text: Run[], link?: (to: number, text: string) => Node): (Node | string)[] {
  return text.flatMap((run) => {
    if (typeof run === "string") return plain(run);
    const [words, marked, to] = run;
    const shown = to === undefined || !link ? plain(words) : [link(to, words)];
    return marked ? h("mark", {}, ...shown) : shown;
  });
}

export interface Actions {
  about: About;
  /** Address of an article in this page. */
  href(heading: Heading): string;
  open(heading: Heading): void;
  search(typed: string): void;
  everywhere(): void;
  more(): void;
}

function item(hit: Hit, open: number | null, actions: Actions): HTMLElement {
  const code = actions.about.codes[hit.code]!.title;
  const link = h(
    "a",
    { href: actions.href(hit), data: { doc: `${hit.doc}` }, aria: { current: hit.doc === open ? "true" : null } },
    h("strong", {}, hit.num),
    " ",
    h("span", { className: "code" }, code),
    hit.path.length > 0 && h("span", { className: "place", lang: "fr" }, hit.path.at(-1)!),
    h("span", { className: "excerpt", lang: "fr" }, ...runs(hit.excerpt)),
  );
  link.addEventListener("click", (event) => {
    if (event.ctrlKey || event.metaKey || event.shiftKey) return;
    event.preventDefault();
    actions.open(hit);
  });
  return h("li", {}, link);
}

/** What was made of the words typed, when it is not what they say. */
function remarks(answer: Answer): HTMLElement | false {
  const lines = answer.words.flatMap(({ typed, choices }) => {
    if (!choices.length) return [words.unknown(words.quoted(typed))];
    if (choices.some(([, worth]) => worth !== 4)) return [];
    return [words.corrected(words.quoted(typed), choices.map(([form]) => words.quoted(form)).join(", "))];
  });
  return lines.length > 0 && h("div", { className: "remark" }, ...lines.map((line) => h("p", {}, line)));
}

export function results(answer: Answer, cost: Cost, open: number | null, count: number, code: number | null, session: number, actions: Actions): Node[] {
  const found = h("div", {}, remarks(answer));
  const named = new Set(answer.first.map((hit) => hit.doc));
  if (answer.named) {
    found.append(h("h2", {}, words.named(answer.named)), h("ol", {}, ...answer.first.map((hit) => item(hit, open, actions))));
  }
  const others = answer.hits.filter((hit) => !named.has(hit.doc));
  if (others.length) {
    if (answer.named) found.append(h("h2", {}, words.others));
    found.append(h("ol", {}, ...others.map((hit) => item(hit, open, actions))));
    if (answer.hits.length === count) found.append(h("button", { type: "button", className: "more", onclick: actions.more }, words.more));
  } else if (!answer.named) {
    found.append(h("p", { className: "nothing" }, code === null ? words.noResult : words.noResultIn(actions.about.codes[code]!.title)));
    if (code !== null) found.append(h("button", { type: "button", onclick: actions.everywhere }, words.everywhere));
  }
  return [costs(answer, cost, session, actions.about), found];
}

function costs(answer: Answer, cost: Cost, session: number, about: About): HTMLElement {
  const requests = cost.rounds.reduce((sum, r) => sum + r.requests, 0);
  const bytes = cost.rounds.reduce((sum, r) => sum + r.bytes, 0);
  const number = (n: number) => n.toLocaleString(document.documentElement.lang);
  const rows = cost.rounds.map((round, i) =>
    h(
      "tr",
      {},
      h("th", { scope: "row" }, `${i + 1}`),
      h("td", {}, `${round.requests}`),
      h("td", {}, size(round.bytes)),
      h("td", { className: "parts" }, round.parts.flatMap((part, kind) => (part ? [`${words.costParts[kind]} ${size(part)}`] : [])).join(", ")),
    ),
  );
  const head = h("tr", {}, ...[words.costRound, words.costRequests, words.costBytes, ""].map((name) => h("th", { scope: "col" }, name)));
  return h(
    "details",
    // The exact figures are for tests/measure.mjs.
    { className: "cost", data: { requests: `${requests}`, bytes: `${bytes}`, rounds: `${cost.rounds.length}`, time: `${Math.round(cost.time)}` } },
    h("summary", {}, words.cost(requests, size(bytes), time(cost.time))),
    h("h2", {}, words.costTitle),
    rows.length > 0 && h("table", {}, h("thead", {}, head), h("tbody", {}, ...rows)),
    h("p", {}, words.costEntries(number(answer.read), number(answer.held), answer.read < answer.held)),
    h("p", {}, words.costAll(size(session), size(about.areas[3]))),
  );
}

/** Before anything is typed. */
export function hints(actions: Pick<Actions, "search">): Node[] {
  const examples = ["harcèlement moral", "1240 code civil", "“force majeure” bail", "vol -aéronef", "L. 761-1 CJA"];
  const tries = examples.map((typed) => h("li", {}, h("button", { type: "button", lang: "fr", onclick: () => actions.search(typed) }, typed)));
  return [h("h2", {}, words.tryThese), h("ul", { className: "examples" }, ...tries), ...words.hints.map((hint) => h("p", { className: "hint" }, hint))];
}
