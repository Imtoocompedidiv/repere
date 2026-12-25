// Uses the built page as a visitor would, in real browsers:
//
//   node tests/page.mjs <folder of an index> [chromium firefox webkit]
//
// Any index will do that holds the Code civil, the Code de commerce and the Code de justice administrative.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { open } from "./browser.mjs";
import { serve } from "./serve.mjs";

const axe = readFileSync(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
const [law, ...engines] = process.argv.slice(2);
const url = "http://localhost:5101/repere/";

/** Bytes of the index sent since the last reset, and what the server should refuse. */
const sent = { requests: 0, bytes: 0 };
let refuse = () => 0;
const server = await serve(law, 5101, (path, bytes) => {
  if (!path.endsWith(".bin")) return 0;
  if (!path.endsWith("root.bin")) {
    sent.requests++;
    sent.bytes += bytes;
  }
  return refuse(path);
});

async function visit(browser, size, body, options = {}) {
  const context = await browser.newContext({ viewport: size, locale: "fr-FR", ...options });
  const page = await context.newPage();
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  // The browser itself reports the requests that the tests make fail.
  page.on("console", (message) => message.type() === "error" && !/Failed to load resource|\.bin/.test(message.text()) && errors.push(message.text()));
  await page.goto(url);
  await page.locator("#results li, #results button").first().waitFor();
  await body(page, context);
  assert.deepEqual(errors, []);
  await context.close();
}

/** Text on the page, with ordinary spaces. */
const read = async (locator) => (await locator.innerText()).replace(/[\u00a0\u202f]/g, " ");

/** Type, and wait for the list that answers. */
async function search(page, typed) {
  await page.fill("#typed", typed);
  await page.waitForFunction((typed) => {
    return new URLSearchParams(location.hash.slice(1)).get("q") === typed && document.querySelector("#results").ariaBusy !== "true";
  }, typed);
}

async function sound(page, state) {
  const wide = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  assert.ok(wide <= 0, `${state}: ${wide} px stick out`);
  if (!(await page.evaluate(() => "axe" in window))) await page.evaluate(axe);
  const { violations } = await page.evaluate(() => window.axe.run(document, { runOnly: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] }));
  assert.deepEqual(violations.map((v) => `${state}: ${v.help}, ${v.nodes[0].html}`), []);
}

const checks = {
  async "finds, opens and says what it cost"(page) {
    await sound(page, "first visit");
    Object.assign(sent, { requests: 0, bytes: 0 });
    await search(page, "harcèlement");
    const cost = await read(page.locator(".cost summary"));
    const [, requests, bytes] = cost.match(/^(\d+) requêtes?, ([\d,]+) ko/);
    assert.equal(Number(requests), sent.requests, cost);
    assert.ok(Math.abs(Number(bytes.replace(",", ".")) * 1000 - sent.bytes) <= 500, `${cost}, ${sent.bytes} bytes sent`);
    assert.ok((await page.locator("#results ol li mark").count()) > 3);
    await sound(page, "results");

    await search(page, "1240 code civil");
    assert.equal(await read(page.locator("#results ol").first().locator("strong")), "1240");
    await page.press("#typed", "Enter");
    await page.getByRole("heading", { name: "Article 1240" }).waitFor();
    assert.match(await read(page.locator(".text")), /^Tout fait quelconque de l'homme, qui cause à autrui un dommage/);
    assert.match(await page.locator(".version a").getAttribute("href"), /^https:\/\/www\.legifrance\.gouv\.fr\/codes\/article_lc\/LEGIARTI\d{12}$/);
    assert.match(await read(page.locator(".path")), /^Code civil\n[^]*responsabilité extracontractuelle/);
    await sound(page, "article");

    await page.getByRole("button", { name: "Article suivant" }).click();
    await page.getByRole("heading", { name: "Article 1241" }).waitFor();
    await page.goBack();
    await page.getByRole("heading", { name: "Article 1240" }).waitFor();
    await page.getByRole("button", { name: "Sommaire" }).click();
    const here = page.locator(".outline [aria-current]");
    await here.waitFor();
    assert.match(await here.innerText(), /responsabilité extracontractuelle en général/);
    await sound(page, "contents");
  },

  async "says how it understood"(page) {
    await search(page, "harcellement zzzqx");
    const remark = await read(page.locator(".remark"));
    assert.match(remark, /harcellement.*Recherche de « harcèlement »/s);
    assert.match(remark, /« zzzqx » ne s’y trouve pas/);
    await search(page, "de la");
    assert.match(await read(page.locator(".nothing")), /Il faut un mot/);
    await search(page, "\"clause pénale de la mer\"");
    assert.match(await read(page.locator(".nothing")), /Aucun article/);
    await sound(page, "nothing found");
    const all = await page.locator("#code option").count();
    assert.ok(all > 5);
    await page.selectOption("#code", { label: "Code de commerce" });
    await search(page, "bail");
    const codes = await page.locator("#results .code").allInnerTexts();
    assert.ok(codes.length === 10 && codes.every((code) => code === "Code de commerce"), codes.join());
    await page.locator("#results .more").click();
    await page.waitForFunction(() => document.querySelectorAll("#results ol li").length === 20);
  },

  async "works from the keyboard"(page) {
    await page.locator("body").press("/");
    await page.keyboard.type("prescription acquisitive");
    await page.locator("#results ol mark").first().waitFor();
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("ArrowDown");
    const wanted = await page.evaluate(() => document.activeElement.querySelector("strong").textContent);
    assert.equal(wanted, await read(page.locator("#results ol strong").nth(1)));
    await page.keyboard.press("Enter");
    await page.waitForFunction((wanted) => document.querySelector("#reading h2")?.textContent.endsWith(wanted), wanted);
  },

  async "gathers a note that lasts"(page) {
    await search(page, "1240 code civil");
    await page.press("#typed", "Enter");
    await page.getByRole("heading", { name: "Article 1240" }).waitFor();
    await page.evaluate(() => {
      const text = document.querySelector(".text p").firstChild;
      getSelection().setBaseAndExtent(text, 0, text, 20);
    });
    await page.getByRole("button", { name: "Citer la sélection" }).click();
    await page.evaluate(() => getSelection().removeAllRanges());
    if (await page.locator("#note").isVisible()) await page.locator("#note .close").click();
    await page.getByRole("button", { name: "Citer l’article" }).click();
    if (await page.locator("#note").isHidden()) await page.locator("#note-button").click();
    await page.getByLabel("Titre de la note").fill("Dossier <b>1</b>");
    await page.locator("#note textarea").first().fill("À vérifier.");
    await sound(page, "note");
    await page.reload();
    await page.getByRole("button", { name: "Note (2)" }).click();
    const down = page.waitForEvent("download");
    await page.getByRole("button", { name: "Télécharger" }).click();
    const file = await down;
    // WebKit writes an underscore for the space.
    assert.match(file.suggestedFilename(), /^Dossier[ _]b1b\.md$/);
    const text = readFileSync(await file.path(), "utf8");
    const pattern = /^# Dossier <b>1<\/b>\n\n## Article 1240, Code civil\n\n> Tout fait quelconque\n\nArticle 1240, Code civil, version en vigueur depuis le 1er octobre 2016\.\nhttps:\/\/www\.legifrance\.gouv\.fr\/codes\/article_lc\/LEGIARTI\d{12}\n\nÀ vérifier\.\n\n## Article 1240/;
    assert.match(text, pattern);
    assert.match(text, /Codes lus au .* conseil juridique\.\n$/);
    await page.getByRole("button", { name: "Vider la note" }).click();
    await page.getByRole("button", { name: "Vider pour de bon ?" }).click();
    assert.match(await read(page.locator("#note")), /La note est vide/);
  },

  async "searches the visitor's documents without sending them"(page) {
    await page.selectOption("#code", "mine");
    const text = "# Faits\n\nLe locataire a <img src=x onerror=alert(1)> reçu son congé.\n\n# Droit\n\nLa résiliation du bail est acquise.\n";
    Object.assign(sent, { requests: 0, bytes: 0 });
    await page.setInputFiles("#files", [
      { name: "dossier.md", mimeType: "text/markdown", buffer: Buffer.from(text) },
      { name: "image.png", mimeType: "image/png", buffer: Buffer.from([137, 80, 0, 0]) },
    ]);
    await page.getByText("1 document, 2 passages").waitFor();
    assert.match(await read(page.locator(".mine")), /image\.png n’est pas un fichier texte/);
    await search(page, "congés");
    await page.locator("#results ol a").click();
    await page.getByRole("heading", { name: "passage 1" }).waitFor();
    assert.equal(await read(page.locator(".text")), "Le locataire a <img src=x onerror=alert(1)> reçu son congé.");
    assert.deepEqual(sent, { requests: 0, bytes: 0 });
    await sound(page, "own documents");
    await page.reload();
    await page.getByRole("heading", { name: "passage 1" }).waitFor();
    if (await page.locator(".back").isVisible()) await page.locator(".back").click();
    await page.getByRole("button", { name: "Retirer dossier.md" }).click();
    await page.locator(".mine li").waitFor({ state: "detached" });
  },

  async "says when the network is gone, and resumes"(page, context) {
    await context.setOffline(true);
    await page.fill("#typed", "usufruit");
    await page.getByRole("alert").waitFor();
    assert.match(await read(page.getByRole("alert")), /Pas de réseau/);
    await context.setOffline(false);
    await page.locator("#results ol mark").first().waitFor();
  },

  async "moves to the new edition when the site is updated"(page) {
    let refused = 0;
    refuse = (path) => (!path.endsWith("root.bin") && refused++ < 1 ? 404 : 0);
    await search(page, "servitude");
    await page.locator("#results ol mark").first().waitFor();
    assert.ok(refused > 1);
    refuse = () => 0;
  },
};

try {
  for (const engine of engines.length ? engines : ["chromium"]) {
    const browser = await open(engine);
    for (const size of [{ width: 1440, height: 900 }, { width: 390, height: 844 }]) {
      for (const [name, check] of Object.entries(checks)) {
        await visit(browser, size, check).catch((error) => {
          error.message = `${engine}, ${size.width} px, ${name}: ${error.message}`;
          throw error;
        });
      }
    }
    await visit(browser, { width: 1440, height: 900 }, async (page) => {
      assert.equal(await page.evaluate(() => document.documentElement.lang), "en");
      assert.match(await read(page.locator("#foot")), /not legal advice/);
      await page.getByRole("button", { name: "Français" }).click();
      await page.getByText("n’est pas un conseil juridique").waitFor();
    }, { locale: "en-GB" });
    console.log(`${engine} ${browser.version()}: ${Object.keys(checks).length} checks at 1440 and 390 px, both languages`);
    await browser.close();
  }
} finally {
  server.closeAllConnections();
  server.close();
}
