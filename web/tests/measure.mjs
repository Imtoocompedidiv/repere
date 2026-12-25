// What queries cost in a browser, and whether the page gives the answers of the native engine:
//
//   repere answers <index> <queries.txt> <answers.jsonl>
//   node tests/measure.mjs <answers.jsonl> <folder of that index | address of a published site>
//
// Cold: the page has just been opened. Warm: the same page is asked everything, one query after
// the other. Bytes are those of the ranges asked, without the headers of HTTP.

import { readFileSync } from "node:fs";
import { open } from "./browser.mjs";
import { serve } from "./serve.mjs";

const [answers, where] = process.argv.slice(2);
const expected = readFileSync(answers, "utf8").trim().split("\n").map((line) => JSON.parse(line));
const server = /^https?:/.test(where) ? null : await serve(where, 5102);
const url = server ? "http://localhost:5102/repere/" : where;
const browser = await open("chromium");

async function newPage() {
  const context = await browser.newContext({ locale: "fr-FR" });
  const page = await context.newPage();
  await page.goto(url);
  await page.locator(".examples").waitFor();
  return page;
}

/** Ask the page. Returns the articles listed and the cost, nothing when it had nothing to look for. */
async function ask(page, query) {
  // The field first gets a query without an answer, to know the next list from the one before.
  await page.fill("#typed", "de");
  await page.locator(".nothing").waitFor();
  await page.fill("#typed", query);
  await page.waitForFunction((q) => new URLSearchParams(location.hash.slice(1)).get("q") === q && document.querySelector("#results").ariaBusy !== "true", query);
  if (!(await page.locator(".cost").count())) return null;
  return page.evaluate(() => {
    const { requests, bytes, rounds, time } = document.querySelector(".cost").dataset;
    const docs = [...document.querySelectorAll("#results ol a")].map((a) => Number(a.dataset.doc));
    return { docs, requests: Number(requests), bytes: Number(bytes), rounds: Number(rounds), ms: Number(time) };
  });
}

const costs = { cold: [], warm: [] };
let different = 0;

async function measure(name, page, { query, hits, named }) {
  const cost = await ask(page, query);
  const wanted = [...named, ...hits.map(([doc]) => doc).filter((doc) => !named.includes(doc))];
  if (`${cost?.docs ?? []}` !== `${wanted}`) {
    different++;
    console.log(`${name} ${JSON.stringify(query)}: ${cost?.docs} instead of ${wanted}`);
  }
  if (cost) costs[name].push(cost);
}

/** Ask queries until none is left, all on one page or each on a new one. */
async function lane(name, queries) {
  let page = await newPage();
  for (const answer of queries) {
    await measure(name, page, answer);
    if (name === "cold") {
      await page.context().close();
      page = await newPage();
    }
  }
}

const queue = expected.values();
const lanes = [lane("warm", expected), lane("cold", queue)];
// Times only mean something over a real network, one page at a time.
if (server) lanes.push(lane("cold", queue), lane("cold", queue));
await Promise.all(lanes);
console.log(`${expected.length} queries, ${different} answered otherwise than by the native engine`);
console.log(`${"".padEnd(16)}${["median", "95%", "most"].map((s) => s.padStart(9)).join("")}`);
for (const [name, list] of Object.entries(costs)) {
  for (const what of ["bytes", "requests", "rounds", ...(server ? [] : ["ms"])]) {
    const values = list.map((cost) => cost[what]).sort((a, b) => a - b);
    const at = (share) => values[Math.min(values.length - 1, Math.floor(values.length * share))];
    console.log(`${`${name} ${what}`.padEnd(16)}${[0.5, 0.95, 1].map((share) => `${at(share)}`.padStart(9)).join("")}`);
  }
}
await browser.close();
server?.closeAllConnections();
server?.close();
process.exitCode = different ? 1 : 0;
