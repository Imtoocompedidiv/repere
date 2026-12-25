// What the page and its worker say to each other.

export interface About {
  edition: string;
  day: string;
  stock: string;
  last: string;
  docs: number;
  codes: { title: string; id: string; first: number }[];
  /** Where the articles end, then the dictionary, the lists and the occurrences. */
  areas: [number, number, number, number];
  shard: number;
}

/** Text, or text that is marked (1) and the article it cites. */
export type Run = string | [text: string, marked: number, to?: number];

export interface Heading {
  doc: number;
  code: number;
  num: string;
  /** Number of the version at Légifrance. */
  id: number;
  from: string;
  until: string | null;
  path: string[];
}

export interface Hit extends Heading {
  excerpt: Run[];
}

export interface Answer {
  /** Nothing to look for: only function words, or only words to leave out. */
  empty: boolean;
  named: number;
  first: Hit[];
  hits: Hit[];
  words: { typed: string; choices: [form: string, worth: number, holders: number][] }[];
  read: number;
  held: number;
  windows: string;
}

export interface Article extends Heading {
  text: (Run[] | { row: Run[][] })[];
  note: string;
  cited: number[];
  before: number | null;
  after: number | null;
}

export type Outline = [depth: number, title: string, first: number][];

/** What a question has cost. */
export interface Cost {
  rounds: { requests: number; bytes: number; parts: number[] }[];
  /** Milliseconds, waiting for the network included. */
  time: number;
}

export type Shelf = "law" | "mine";

export type Ask =
  | { id: number; shelf: Shelf; question: string; replaces: boolean }
  | { id: number; bring: string };

export type Reply =
  | { id: number; done: unknown; cost: Cost }
  | { id: number; stale: true }
  | { id: number; error: "offline" | "broken" }
  | { opened: About; bytes: number }
  | { failed: "offline" | "broken" };
