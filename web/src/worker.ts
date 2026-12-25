// Runs the engine away from the page, and fetches the bytes it asks for.

import { Engine } from "./engine-memory.ts";
import type { About, Ask, Cost, Reply, Shelf } from "./protocol.ts";
import reader from "./reader.wasm?url";
import writer from "./writer.wasm?url";

const LAW = `${import.meta.env.BASE_URL}law/`;
const shelves: Partial<Record<Shelf, Engine>> = {};
let about: About;
let latest = 0;

const post = (reply: Reply) => postMessage(reply);

class Moved extends Error {}

async function get(url: string, options?: RequestInit): Promise<Response> {
  for (let attempt = 0; ; attempt++) {
    try {
      const response = await fetch(url, options);
      if (response.ok) return response;
      if (response.status === 404) throw new Moved(url);
      if (attempt === 2) throw new Error(`${url}: ${response.status}`);
    } catch (error) {
      if (attempt === 2 || error instanceof Moved) throw error;
    }
    await new Promise((resolve) => setTimeout(resolve, 300 * 3 ** attempt));
  }
}

async function open(): Promise<void> {
  // The root names the files that go with it, so it is always asked for again.
  const [engine, root] = await Promise.all([
    Engine.load(get(reader)),
    get(`${LAW}root.bin`, { cache: "no-cache" }).then((r) => r.bytes?.() ?? r.arrayBuffer().then((b) => new Uint8Array(b))),
  ]);
  engine.open(root);
  shelves.law = engine;
  about = (engine.ask("about") as { done: About }).done;
  post({ opened: about, bytes: root.length });
}

async function range(from: number, to: number): Promise<Uint8Array> {
  const shard = Math.floor(from / about.shard);
  const start = shard * about.shard;
  const end = Math.min(to, start + about.shard);
  const response = await get(`${LAW}${about.edition}/${shard}.bin`, { headers: { Range: `bytes=${from - start}-${end - start - 1}` } });
  let bytes = new Uint8Array(await response.arrayBuffer());
  // A server that ignores ranges sends the whole file.
  if (response.status === 200) bytes = bytes.slice(from - start, end - start);
  if (end === to) return bytes;
  const rest = await range(end, to);
  const joined = new Uint8Array(to - from);
  joined.set(bytes);
  joined.set(rest, bytes.length);
  return joined;
}

async function answer(id: number, shelf: Shelf, question: string, replaces: boolean): Promise<void> {
  await opening;
  const start = performance.now();
  const rounds: Cost["rounds"] = [];
  let moves = 0;
  for (;;) {
    // Something else has been typed since: nobody waits for this answer.
    if (replaces && id !== latest) return post({ id, stale: true });
    const engine = shelves[shelf];
    if (!engine) return post({ id, done: null, cost: { rounds, time: 0 } });
    const reply = engine.ask(question);
    if ("done" in reply) return post({ id, done: reply.done, cost: { rounds, time: performance.now() - start } });
    const parts = [0, 0, 0, 0, 0];
    let bytes = 0;
    for (const [from, to] of reply.need) {
      const area = about.areas.findIndex((end) => from < end);
      parts[area < 0 ? 4 : area] += to - from;
      bytes += to - from;
    }
    rounds.push({ requests: reply.need.length, bytes, parts });
    try {
      await Promise.all(reply.need.map(async ([from, to]) => engine.give(from, await range(from, to))));
    } catch (error) {
      if (!(error instanceof Moved) || ++moves > 2) throw error;
      // The site was updated since the page was opened: start again on the new files.
      await open();
    }
  }
}

/** `fetch` rejects with a TypeError when there is no network. */
const reason = (error: unknown) => (error instanceof TypeError ? "offline" : "broken");

const opening = open();
opening.catch((error) => post({ failed: reason(error) }));

addEventListener("message", async ({ data }: MessageEvent<Ask>) => {
  const { id } = data;
  try {
    if ("bring" in data) {
      const engine = await Engine.load(get(writer));
      engine.bring(data.bring);
      shelves.mine = engine;
      post({ id, done: (engine.ask("about") as { done: About }).done, cost: { rounds: [], time: 0 } });
      return;
    }
    if (data.replaces) latest = id;
    await answer(id, data.shelf, data.question, data.replaces);
  } catch (error) {
    post({ id, error: reason(error) });
  }
});
