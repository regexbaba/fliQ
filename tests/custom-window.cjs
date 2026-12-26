// Optional browser test of the "Custom" window. Run with Node, Playwright and Chromium.
const { test } = require("node:test");
const assert = require("node:assert/strict");
const { pathToFileURL } = require("node:url");
const { resolve } = require("node:path");
const { readFileSync } = require("node:fs");
const { chromium } = require("playwright");

const UI_URL = pathToFileURL(resolve(__dirname, "../fliq-settings/ui/custom.html")).href;
const strings = language => Object.fromEntries(
  readFileSync(resolve(__dirname, `../assets/locales/${language}/main.ftl`), "utf8").split(/\r?\n/)
    .map(line => /^(ui-custom-[\w-]+) = (.*)$/.exec(line)).filter(Boolean).map(m => [m[1], m[2]]));

const PHOTOS = { version: 1, names: ["a.jpg", "b.png"], count: 2, videos: false, sections: ["aspect", "resize", "fit-size", "text"] };
const VIDEO = { version: 1, names: ["a.mp4"], count: 1, videos: true, sections: ["aspect", "fit-video"] };
const PDF = { version: 1, names: ["a.pdf"], count: 1, videos: false, sections: ["pages", "shrink", "lock", "unlock", "text"] };

let browser;
test.before(async () => { browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL }); });
test.after(() => browser.close());

async function open(files, language = "en", viewport = { width: 804, height: 660 }) {
  const page = await browser.newPage({ viewport });
  page.setDefaultTimeout(5000);
  page.errors = [];
  page.on("pageerror", error => page.errors.push(error.message));
  await page.addInitScript(first => {
    window.started = [];
    window.__FLIQ_CUSTOM__ = first;
    window.__TAURI__ = { core: { invoke: async (command, args) => {
      if (command === "custom_start") {
        if (window.refuse) throw window.refuse;
        window.started.push(args.choice);
      } else if (command === "custom_files") {
        const next = window.next;
        window.next = null;
        return next;
      } else if (command === "custom_preview") {
        throw new Error("no thumbnail");
      } else if (command === "custom_close") {
        window.left = true;
      }
    } } };
  }, { strings: strings(language), language, files, resize: "1920x1080", target_kb: 1000, video_target_kb: 25000, pages: "1" });
  await page.goto(UI_URL);
  page.start = async () => {
    await page.locator("#start").click();
    const choice = await page.evaluate(() => window.started.pop());
    if (choice) await page.evaluate(() => { document.getElementById("start").disabled = false; });
    return choice;
  };
  return page;
}

test("formats show their shape and send the chosen one", async () => {
  const page = await open(PHOTOS);
  assert.equal(await page.locator("#file-name").textContent(), "a.jpg");
  assert.equal(await page.locator("#file-more").textContent(), "and 1 more");
  assert.equal(await page.locator(".ratio svg").count(), 8);
  for (const row of await page.locator(".ratio").all()) {
    const [w, h] = (await row.locator("small").textContent()).split(" × ").map(Number);
    const icon = await row.locator("rect").evaluate(r => [+r.getAttribute("width"), +r.getAttribute("height")]);
    const [a, b] = (await row.locator(".ratio-name").textContent()).split(":").map(Number);
    assert.equal(w * b, h * a);
    assert.ok(Math.abs(icon[0] / icon[1] - w / h) < 0.01);
  }
  assert.deepEqual(await page.start(), { action: "aspect", ratio: "9:16", fill: "crop", full: false, limit_kb: null });
  await page.locator('.ratio:has([value="4:5"])').click();
  await page.locator('#fills [value="blur"]').click();
  await page.locator("#limit").selectOption("19000");
  await page.locator(".switch:has(#full)").click();
  assert.deepEqual(await page.start(), { action: "aspect", ratio: "4:5", fill: "blur", full: true, limit_kb: 19000 });
  await page.locator("#limit").selectOption("other");
  await page.locator("#limit-other").fill("many");
  assert.equal(await page.start(), undefined);
  assert.equal(await page.locator("#limit-other").getAttribute("aria-invalid"), "true");
  await page.locator("#limit-other").fill("1,5 MB");
  assert.equal((await page.start()).limit_kb, 1500);
  assert.deepEqual(page.errors, []);
});

test("sizes, presets and values that the engine refuses", async () => {
  const page = await open(PHOTOS);
  await page.locator("#tab-resize").click();
  await page.locator("#resize").fill("800 × 600");
  assert.deepEqual(await page.start(), { action: "resize", size: "800x600" });
  await page.locator("#tab-fit-size").click();
  assert.equal(await page.locator("#fit").inputValue(), "1 MB");
  await page.locator("#fit-presets button", { hasText: "Discord" }).click();
  assert.deepEqual(await page.start(), { action: "fit-size", kb: 19000 });
  await page.evaluate(() => { window.refuse = "invalid"; });
  await page.start();
  assert.equal(await page.locator("#fit").getAttribute("aria-invalid"), "true");
  await page.evaluate(() => { window.refuse = "Disk full"; });
  await page.start();
  assert.match(await page.locator("#status").textContent(), /Disk full/);
  await page.keyboard.press("Escape");
  assert.equal(await page.evaluate(() => window.left), true);
});

test("videos have their own limits and no full resolution", async () => {
  const page = await open(VIDEO, "tr");
  assert.equal(await page.locator("#full-row").isVisible(), false);
  assert.equal(await page.locator("#video-hint").isVisible(), true);
  assert.match(await page.locator("#limit").textContent(), /WhatsApp · 15 MB/);
  await page.locator("#tab-fit-video").click();
  assert.deepEqual(await page.start(), { action: "fit-video", kb: 25000 });
});

test("PDF options check the password and follow the keyboard", async () => {
  const page = await open(PDF);
  await page.locator("#pages").fill("2-4");
  assert.deepEqual(await page.start(), { action: "extract-pages", pages: "2-4" });
  await page.locator("#tab-pages").focus();
  await page.keyboard.press("ArrowDown");
  assert.deepEqual(await page.start(), { action: "compress-pdf" });
  await page.locator("#tab-lock").click();
  assert.equal(await page.start(), undefined);
  await page.locator("#password").fill("ğizli 1");
  await page.locator("#again").fill("gizli 1");
  assert.equal(await page.start(), undefined);
  assert.equal(await page.locator("#status").textContent(), "The passwords differ.");
  await page.locator("#again").fill("ğizli 1");
  assert.deepEqual(await page.start(), { action: "lock-pdf", password: "ğizli 1" });
  assert.equal(await page.locator("#password").getAttribute("type"), "password");
  await page.locator("#tab-unlock").click();
  assert.equal(await page.locator("#again-row").isVisible(), false);
  assert.deepEqual(await page.start(), { action: "unlock-pdf", password: "ğizli 1" });
  await page.locator("#tab-text").click();
  assert.deepEqual(await page.start(), { action: "extract-text" });
});

test("a new selection replaces the files, and nothing in common stops the job", async () => {
  const page = await open(PHOTOS);
  await page.locator("#tab-text").click();
  await page.evaluate(files => { window.next = { ...files, version: 2 }; }, PDF);
  await page.locator("#tab-lock").waitFor();
  assert.equal(await page.locator("#tab-text").getAttribute("aria-selected"), "true");
  await page.evaluate(files => { window.next = { ...files, version: 3, sections: [] }; }, PDF);
  await page.locator("#mixed").waitFor();
  assert.equal(await page.locator("#start").isDisabled(), true);
});

test("nothing is cut off in either language or in a small window", async () => {
  for (const language of ["en", "tr"]) {
    for (const [files, viewport] of [[PHOTOS, undefined], [VIDEO, { width: 604, height: 380 }], [PDF, { width: 604, height: 380 }]]) {
      const page = await open(files, language, viewport);
      for (const section of files.sections) {
        await page.locator(`#tab-${section}`).click();
        const wide = await page.evaluate(() => [...document.querySelectorAll(".app-main, .custom-footer, .app-nav")]
          .filter(node => node.scrollWidth > node.clientWidth + 1).map(node => node.className));
        assert.deepEqual(wide, [], `${language} ${section}`);
      }
      const missing = await page.evaluate(() => [...document.querySelectorAll("[data-text]")]
        .filter(node => !node.textContent || node.textContent === node.dataset.text).map(node => node.dataset.text));
      assert.deepEqual(missing, []);
      if (process.env.FLIQ_SHOTS) {
        await page.locator(`#tab-${files.sections[0]}`).click();
        await page.screenshot({ path: `${process.env.FLIQ_SHOTS}/${language}-${files.names[0]}.png` });
      }
      await page.close();
    }
  }
});
