// The worker as the page sees it: questions and promises.

import type { About, Answer, Article, Ask, Cost, Heading, Outline, Reply, Shelf } from "./protocol.ts";

export class Failure extends Error {
  readonly reason: "offline" | "broken";
  constructor(reason: "offline" | "broken") {
    super(reason);
    this.reason = reason;
  }
}

interface Waiting {
  done(value: { value: unknown; cost: Cost } | null): void;
  fail(error: Failure): void;
}

const worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
const waiting = new Map<number, Waiting>();
let last = 0;

const first = Promise.withResolvers<{ about: About; bytes: number }>();
/** The root of the index is there, and questions may be asked. */
export const ready = first.promise;

let listener = (_about: About) => {};
/** The site was updated under an open page: positions of articles have changed. */
export const onEdition = (listen: typeof listener) => (listener = listen);

worker.addEventListener("message", ({ data }: MessageEvent<Reply>) => {
  if ("failed" in data) return first.reject(new Failure(data.failed));
  if ("opened" in data) {
    first.resolve({ about: data.opened, bytes: data.bytes });
    return listener(data.opened);
  }
  const asked = waiting.get(data.id);
  waiting.delete(data.id);
  if ("error" in data) asked?.fail(new Failure(data.error));
  else asked?.done("stale" in data ? null : { value: data.done, cost: data.cost });
});

type Rest<T> = T extends unknown ? Omit<T, "id"> : never;

function send(ask: Rest<Ask>): Promise<{ value: unknown; cost: Cost } | null> {
  const id = ++last;
  return new Promise((done, fail) => {
    waiting.set(id, { done, fail });
    worker.postMessage({ id, ...ask });
  });
}

async function ask<T>(shelf: Shelf, question: string): Promise<T> {
  const reply = await send({ shelf, question, replaces: false });
  return reply!.value as T;
}

/** Nothing when another search was started before this one ended. */
export async function search(shelf: Shelf, typed: string, count: number, code: number | null) {
  const reply = await send({ shelf, question: `search\n${count}\n${code ?? ""}\n${typed}`, replaces: true });
  return reply && { answer: reply.value as Answer, cost: reply.cost };
}

export async function article(shelf: Shelf, doc: number, typed: string) {
  const reply = await send({ shelf, question: `article\n${doc}\n${typed}`, replaces: false });
  return { article: reply!.value as Article, cost: reply!.cost };
}

export const labels = (shelf: Shelf, docs: number[]) => ask<Heading[]>(shelf, `labels\n${docs.join(" ")}`);
export const find = (code: number, num: string) => ask<Heading | null>("law", `find\n${code}\n${num}`);
export const outline = (code: number) => ask<Outline>("law", `outline\n${code}`);

/** Index documents in the page. The previous ones are forgotten. */
export async function bring(documents: { title: string; text: string }[]): Promise<About> {
  const text = documents.map((d) => `${d.title.replace(/[\n\u0001]/g, " ")}\n${d.text.replaceAll("\u0001", " ")}`).join("\u0001");
  return (await send({ bring: text }))!.value as About;
}
