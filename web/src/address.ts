// The address after its #: what is searched, where, and what is open.

import type { About } from "./protocol.ts";

export interface State {
  typed: string;
  /** Position of the code searched. */
  code: number | null;
  mine: boolean;
  /** Code and number of the article open. The number of a passage in the visitor's documents. */
  at: { code: number; num: string } | null;
  /** Code whose contents are shown. */
  contents: number | null;
}

/** Codes go by their identifier at Légifrance: their position may change from one edition to the next. */
export function parse(hash: string, { codes }: About): State {
  const given = new URLSearchParams(hash.replace(/^#/, ""));
  const position = (id: string | null | undefined) => codes.findIndex((c) => c.id === id);
  const named = (name: string) => {
    const at = position(given.get(name));
    return at < 0 ? null : at;
  };
  const mine = given.has("d");
  const [where, num] = (given.get("a") ?? "").split("/");
  const at = mine ? (num ? Number(where) : -1) : position(where);
  return { typed: given.get("q") ?? "", code: named("c"), mine, at: num && at >= 0 ? { code: at, num } : null, contents: named("s") };
}

export function address({ typed, code, mine, at, contents }: State, { codes }: About): string {
  const parts = new URLSearchParams();
  if (typed) parts.set("q", typed);
  if (mine) parts.set("d", "");
  else if (code !== null) parts.set("c", codes[code]!.id);
  if (at) parts.set("a", `${mine ? at.code : codes[at.code]!.id}/${at.num}`);
  if (contents !== null) parts.set("s", codes[contents]!.id);
  return `#${parts}`;
}
