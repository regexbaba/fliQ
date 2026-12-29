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

const PHOTOS = { version: 1, names: ["a.jpg", "b.png"], count: 2, videos: false, section: null, clicks: 1, sections: ["aspect", "resize", "fit-size", "text"] };
const VIDEO = { version: 1, names: ["a.mp4"], count: 1, videos: true, sections: ["aspect", "fit-video"] };
const PDF = { version: 1, names: ["a.pdf"], count: 1, videos: false, sections: ["pages", "shrink", "lock", "unlock", "text"] };

let browser;
test.before(async () => { browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL }); });
test.after(() => browser.close());

const JPG = { width: 4000, height: 3000, bytes: 3_214_000, format: "jpg" };

async function open(files, language = "en", viewport = { width: 804, height: 660 }, details = JPG, listed = []) {
  const page = await browser.newPage({ viewport });
  page.setDefaultTimeout(5000);
  page.errors = [];
  page.on("pageerror", error => page.errors.push(error.message));
  await page.addInitScript(first => {
    window.started = [];
    window.tried = [];
    window.colored = 0;
    window.color = "#336699";
    window.details = first.details;
    window.made = { width: 1200, height: 900, bytes: 214_300, format: "jpg" };
    window.__FLIQ_CUSTOM__ = first;
    window.__TAURI__ = { core: { invoke: async (command, args) => {
      if (command === "custom_start") {
        if (window.refuse) throw window.refuse;
        window.started.push(args.choice);
        window.placed = args.order;
      } else if (command === "custom_files") {
        const next = window.next;
        window.next = null;
        return next;
      } else if (command === "custom_preview") {
        if (!first.thumbnail) throw new Error("no thumbnail");
        return Uint8Array.from(atob(first.thumbnail), c => c.charCodeAt(0)).buffer;
      } else if (command === "custom_details") {
        if (!window.details) throw "unreadable";
        return window.details;
      } else if (command === "custom_color") {
        window.colored += 1;
        if (window.color === null) throw "unreadable";
        return window.color;
      } else if (command === "custom_trial") {
        window.tried.push(args.choice);
        if (window.trialError) throw window.trialError;
        return window.made;
      } else if (command === "custom_order") {
        return first.listed;
      } else if (command === "custom_pages") {
        if (args.index === 9) throw "locked";
        return args.index + 2;
      } else if (command === "custom_thumb") {
        window.thumbs = [...window.thumbs ?? [], args.index];
        throw "none";
      } else if (command === "custom_close") {
        window.left = true;
      }
    } } };
  }, { strings: strings(language), language, files, details, listed, thumbnail: process.env.FLIQ_THUMB && readFileSync(process.env.FLIQ_THUMB).toString("base64"), target_kb: 1000, video_target_kb: 25000, pages: "1" });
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

test("presets and values that the engine refuses", async () => {
  const page = await open(PHOTOS);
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

const resize = choice => ({ action: "resize", shape: null, to: null, limit_kb: null, ...choice });
const ONE = { ...PHOTOS, names: ["a.jpg"], count: 1, section: "resize" };

test("the menu entry opens the size, and one side follows the other", async () => {
  const page = await open(ONE);
  assert.equal(await page.locator("#tab-resize").getAttribute("aria-selected"), "true");
  const width = page.locator("#size-width");
  const height = page.locator("#size-height");
  await page.waitForFunction(() => document.getElementById("size-width").value === "4000");
  assert.equal(await height.inputValue(), "3000");
  assert.equal(await page.evaluate(() => document.activeElement.id), "size-width");
  await width.fill("1200");
  assert.equal(await height.inputValue(), "900");
  assert.deepEqual(await page.start(), resize({ exact: "1200x" }));
  await height.fill("600");
  assert.equal(await width.inputValue(), "800");
  assert.deepEqual(await page.start(), resize({ exact: "x600" }));
  await page.locator("#long-presets button", { hasText: "1920" }).click();
  assert.deepEqual([await width.inputValue(), await height.inputValue()], ["1920", "1440"]);
  await width.fill("0");
  assert.equal(await page.start(), undefined);
  assert.equal(await width.getAttribute("aria-invalid"), "true");
  await page.locator('#size-mode [value="percent"]').click();
  assert.equal(await width.isVisible(), false);
  await page.locator("#percent-presets button", { hasText: "200%" }).click();
  assert.deepEqual(await page.start(), resize({ exact: "200%" }));
  await page.locator("#size-percent").fill("401");
  assert.equal(await page.start(), undefined);
  assert.deepEqual(page.errors, []);
});

test("a free size offers a background, a format and a limit", async () => {
  const page = await open(ONE);
  await page.waitForFunction(() => document.getElementById("size-width").value === "4000");
  assert.equal(await page.locator("#shape-row").isVisible(), false);
  await page.locator(".switch:has(#lock-ratio)").click();
  await page.locator("#size-width").fill("1000");
  await page.locator("#size-height").fill("1000");
  assert.deepEqual(await page.start(), resize({ exact: "1000x1000", shape: "crop" }));
  const frame = page.locator("#size-frame");
  const shape = await frame.evaluate(node => [node.offsetWidth, node.offsetHeight]);
  assert.equal(shape[0], shape[1]);
  await page.locator('#shapes [value="color"]').click();
  await page.locator("#shape-color").fill("#ff8800");
  await page.locator("#size-format").selectOption("webp");
  await page.locator("#size-limit").selectOption("5000");
  assert.equal(await page.locator("#color-name").textContent(), "#ff8800");
  assert.equal(await frame.evaluate(node => getComputedStyle(node).backgroundColor), "rgb(255, 136, 0)");
  assert.deepEqual(await page.start(), resize({ exact: "1000x1000", shape: "#ff8800", to: "webp", limit_kb: 5000 }));
  await page.locator('#shapes [value="transparent"]').click();
  await page.locator("#size-limit").selectOption("other");
  await page.locator("#size-limit-other").fill("250 KB");
  assert.deepEqual(await page.start(), resize({ exact: "1000x1000", shape: "transparent", to: "webp", limit_kb: 250 }));
});

test("image color picks the picture's own color until released", async () => {
  const page = await open(ONE);
  await page.waitForFunction(() => document.getElementById("size-width").value === "4000");
  const row = page.locator("#color-row");
  const own = page.locator("#own-color");
  const frame = page.locator("#size-frame");
  assert.equal(await row.isVisible(), false);
  await page.locator(".switch:has(#lock-ratio)").click();
  assert.equal(await row.isVisible(), false);
  await page.locator('#shapes [value="color"]').click();
  assert.equal(await row.isVisible(), true);
  assert.equal(await own.textContent(), "Image color");
  assert.equal(await own.getAttribute("aria-pressed"), "false");

  await own.click();
  assert.equal(await own.getAttribute("aria-pressed"), "true");
  await page.locator("#color-name", { hasText: "#336699" }).waitFor();
  assert.equal(await page.evaluate(() => window.colored), 1);
  assert.equal(await page.locator("#shape-color").inputValue(), "#336699");
  assert.equal(await frame.evaluate(node => getComputedStyle(node).backgroundColor), "rgb(51, 102, 153)");
  assert.deepEqual(await page.start(), resize({ exact: "4000x3000", shape: "own-color" }));
  await page.waitForFunction(() => window.tried.at(-1)?.shape === "own-color");

  await page.locator("#shape-color").fill("#ff8800");
  assert.equal(await own.getAttribute("aria-pressed"), "false");
  assert.equal(await page.locator("#color-name").textContent(), "#ff8800");
  assert.deepEqual(await page.start(), resize({ exact: "4000x3000", shape: "#ff8800" }));

  // A second click on the pressed button releases it and keeps the shown color as hex.
  await own.click();
  await page.locator("#color-name", { hasText: "#336699" }).waitFor();
  assert.equal(await page.evaluate(() => window.colored), 2);
  await own.click();
  assert.equal(await own.getAttribute("aria-pressed"), "false");
  assert.equal(await page.evaluate(() => window.colored), 2);
  assert.equal(await page.locator("#shape-color").inputValue(), "#336699");
  assert.deepEqual(await page.start(), resize({ exact: "4000x3000", shape: "#336699" }));
  assert.deepEqual(page.errors, []);
});

test("image color hints for multiple files, follows new selections and survives errors", async () => {
  const many = { ...PHOTOS, section: "resize" };
  const page = await open(many);
  await page.waitForFunction(() => document.getElementById("size-width").value === "4000");
  await page.locator(".switch:has(#lock-ratio)").click();
  await page.locator('#shapes [value="color"]').click();
  const own = page.locator("#own-color");
  await own.click();
  await page.locator("#color-name", { hasText: "#336699" }).waitFor();
  assert.equal(await page.locator("#size-note").textContent(), strings("en")["ui-custom-own-color-hint"]);

  await page.evaluate(files => {
    window.color = "#22aa55";
    window.next = { ...files, version: 2, clicks: 2, names: ["b.png", "c.png"] };
  }, many);
  await page.locator("#color-name", { hasText: "#22aa55" }).waitFor();
  assert.equal(await page.evaluate(() => window.colored), 2);
  assert.equal(await page.locator("#shape-color").inputValue(), "#22aa55");
  assert.equal(await page.locator("#size-frame").evaluate(node => getComputedStyle(node).backgroundColor), "rgb(34, 170, 85)");
  assert.equal(await own.getAttribute("aria-pressed"), "true");

  await own.click();
  await page.evaluate(() => { window.color = null; });
  await own.click();
  await page.waitForFunction(() => window.colored === 3);
  // The color of another picture must not stay on screen.
  assert.equal(await page.locator("#color-name").textContent(), "");
  assert.equal(await own.getAttribute("aria-pressed"), "true");
  assert.deepEqual(await page.start(), resize({ exact: "4000x3000", shape: "own-color" }));
  assert.deepEqual(page.errors, []);
});

test("the preview tells the size of the file before and after", async () => {
  const page = await open(ONE);
  const after = page.locator("#size-after");
  await page.locator("#size-before", { hasText: "4000 × 3000JPG · 3.21 MB" }).waitFor();
  // Several quick changes lead to one attempt with the last value.
  await page.waitForFunction(() => window.tried.length === 1);
  await page.locator("#size-width").pressSequentially("1200");
  await page.waitForFunction(() => window.tried.length === 2);
  assert.equal(await page.evaluate(() => window.tried[1].exact), "1200x");
  await page.locator("#size-after", { hasText: "1200 × 900JPG · 214 KB" }).waitFor();
  await page.evaluate(() => { window.trialError = "Too small a limit"; });
  await page.locator("#size-format").selectOption("png");
  await page.locator("#size-note", { hasText: "Too small a limit" }).waitFor();
  assert.equal(await after.textContent(), "1200 × 900PNG");
  // Another click brings another picture with its own size.
  await page.evaluate(files => {
    window.trialError = null;
    window.details = { width: 600, height: 800, bytes: 900, format: "png" };
    window.made = window.details;
    window.next = { ...files, version: 2, clicks: 2, names: ["b.png"] };
  }, ONE);
  await page.locator("#size-before", { hasText: "600 × 800PNG · 900 B" }).waitFor();
  assert.equal(await page.locator("#size-width").inputValue(), "600");
  await page.locator("#size-note", { hasText: "Nothing changes" }).waitFor();
  assert.deepEqual(page.errors, []);
});

test("a picture that cannot be measured still accepts a size", async () => {
  const page = await open(ONE, "en", undefined, null);
  await page.locator("#size-width").fill("640");
  assert.equal(await page.locator("#size-height").inputValue(), "");
  assert.deepEqual(await page.start(), resize({ exact: "640x" }));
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

const list = (...names) => names.map((name, i) => ({ index: names.length - 1 - i, name, path: `C:\\Scans\\${name}`, folder: null, pages: null }));
const PDFS = { ...PDF, names: ["c.pdf", "b.pdf", "a.pdf"], count: 3, section: "merge", clicks: 1, sections: [...PDF.sections, "merge"] };

test("files of one PDF can be put in another order", async () => {
  const page = await open(PDFS, "en", undefined, JPG, list("a.pdf", "b.pdf", "c.pdf"));
  const names = () => page.locator(".order-title").allTextContents();
  const row = name => page.locator(".order-row", { hasText: name });
  await page.locator("#order-total", { hasText: "3 files · 9 pages" }).waitFor();
  assert.deepEqual(await names(), ["a.pdf", "b.pdf", "c.pdf"]);
  assert.equal(await row("a.pdf").locator(".order-count").textContent(), "4 pages");
  assert.deepEqual(await page.start(), { action: "merge-pdf" });
  assert.deepEqual(await page.evaluate(() => window.placed), { version: 1, files: [2, 1, 0] });

  // The focus stays on the arrow, also at the end of the list.
  const down = page.getByRole("button", { name: "Move down: a.pdf" });
  await down.click();
  await down.press("Enter");
  assert.deepEqual(await names(), ["b.pdf", "c.pdf", "a.pdf"]);
  assert.equal(await down.getAttribute("aria-disabled"), "true");
  assert.equal(await page.evaluate(() => document.activeElement.ariaLabel), "Move down: a.pdf");
  assert.equal(await page.locator("#order-said").textContent(), "a.pdf: 3 / 3");
  await down.press("Home");
  assert.deepEqual(await names(), ["a.pdf", "b.pdf", "c.pdf"]);
  await page.locator("#order-reverse").click();
  assert.equal(await page.locator(".order-move[aria-disabled]").count(), 2);
  assert.deepEqual(await names(), ["c.pdf", "b.pdf", "a.pdf"]);
  await row("a.pdf").dragTo(row("c.pdf"), { targetPosition: { x: 200, y: 6 } });
  assert.deepEqual(await names(), ["a.pdf", "c.pdf", "b.pdf"]);
  await page.start();
  assert.deepEqual((await page.evaluate(() => window.placed)).files, [2, 0, 1]);

  // A file that Explorer hands over later joins at the end of a changed order,
  // and the row in use keeps the focus.
  await page.getByRole("button", { name: "Move up: c.pdf" }).focus();
  await page.evaluate(files => {
    window.__FLIQ_CUSTOM__.listed = [{ index: 3, name: "0.pdf", path: "", folder: "Old", pages: 1 }, ...window.__FLIQ_CUSTOM__.listed];
    window.next = { ...files, version: 2, count: 4 };
  }, PDFS);
  await row("0.pdf").waitFor();
  assert.deepEqual(await names(), ["a.pdf", "c.pdf", "b.pdf", "0.pdf"]);
  assert.equal(await page.evaluate(() => document.activeElement.ariaLabel), "Move up: c.pdf");
  assert.equal(await row("0.pdf").locator(".order-count").textContent(), "1 page");
  await page.evaluate(() => { window.refuse = "changed"; });
  await page.start();
  assert.match(await page.locator("#status").textContent(), /Check the order/);
  await page.locator("#order-name").click();
  await page.waitForFunction(() => document.querySelector(".order-title").textContent === "0.pdf");
  assert.deepEqual(page.errors, []);
});

test("the files are read only for their own section", async () => {
  const page = await open({ ...PDFS, section: "pages" }, "en", undefined, JPG, list("a.pdf", "b.pdf", "c.pdf"));
  await page.locator("#panel-pages").waitFor();
  assert.equal(await page.locator(".order-row").count(), 0);
  // Without the list there is no order to start with.
  await page.evaluate(() => { window.__FLIQ_CUSTOM__.listed = null; });
  await page.locator("#tab-merge").click();
  assert.equal(await page.start(), undefined);
  assert.match(await page.locator("#status").textContent(), /Check the order/);
  assert.deepEqual(page.errors, []);
});

test("a long list reads what is on screen, and other jobs send no order", async () => {
  const many = Array.from({ length: 300 }, (_, i) => `${i}.png`);
  const files = { ...PHOTOS, count: 300, section: "combine", sections: [...PHOTOS.sections, "combine"] };
  const page = await open(files, "tr", undefined, JPG, list(...many).map(file => ({ ...file, pages: 1 })));
  await page.locator("#order-total", { hasText: "300 dosya · 300 sayfa" }).waitFor();
  await page.waitForFunction(() => window.thumbs?.length > 5);
  assert.ok(await page.evaluate(() => window.thumbs.length) < 40);
  assert.deepEqual(await page.start(), { action: "combine-pdf" });
  await page.locator("#tab-text").click();
  await page.start();
  assert.equal(await page.evaluate(() => window.placed), null);
  // Another click brings other files.
  await page.evaluate(files => {
    window.__FLIQ_CUSTOM__.listed = window.__FLIQ_CUSTOM__.listed.slice(0, 2);
    window.next = { ...files, version: 2, clicks: 2, count: 2 };
  }, files);
  await page.locator("#order-total", { hasText: "2 dosya · 2 sayfa" }).waitFor();
  assert.deepEqual(page.errors, []);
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
    for (const [files, viewport] of [[PHOTOS, undefined], [PHOTOS, { width: 604, height: 380 }], [VIDEO, { width: 604, height: 380 }], [PDF, { width: 604, height: 380 }], [PDFS, undefined], [PDFS, { width: 604, height: 380 }]]) {
      const page = await open(files, language, viewport, JPG, list("A scan with a rather long name that needs more than one line 1.pdf", "b.pdf", "c.pdf"));
      for (const section of files.sections) {
        await page.locator(`#tab-${section}`).click();
        const wide = await page.evaluate(() => [...document.querySelectorAll(".app-main, .custom-footer, .app-nav")]
          .filter(node => node.scrollWidth > node.clientWidth + 1).map(node => node.className));
        assert.deepEqual(wide, [], `${language} ${section}`);
        if (section === "merge" && process.env.FLIQ_SHOTS) await page.screenshot({ path: `${process.env.FLIQ_SHOTS}/${language}${viewport ? "-small" : ""}-merge.png` });
      }
      if (files.sections.includes("resize")) {
        await page.locator("#tab-resize").click();
        for (const step of [null, ".switch:has(#lock-ratio)", '#shapes [value="color"]', '#own-color', '#size-mode [value="percent"]']) {
          if (step) await page.locator(step).click();
          const cut = await page.evaluate(() => [...document.querySelectorAll("#panel-resize .custom-row, #panel-resize .segmented-btn, .app-main")]
            .filter(node => node.offsetParent && node.scrollWidth > node.clientWidth + 1).map(node => node.id || node.className));
          assert.deepEqual(cut, [], `${language} ${step}`);
          if (process.env.FLIQ_SHOTS) {
            await page.waitForTimeout(500);
            await page.screenshot({ path: `${process.env.FLIQ_SHOTS}/${language}${viewport ? "-small" : ""}-resize-${(step ?? "size").replace(/\W+/g, "")}.png` });
          }
        }
      }
      const missing = await page.evaluate(() => [...document.querySelectorAll("[data-text]")]
        .filter(node => !node.textContent || node.textContent === node.dataset.text).map(node => node.dataset.text));
      assert.deepEqual(missing, []);
      if (process.env.FLIQ_SHOTS) {
        await page.locator(`#tab-${files.sections[0]}`).click();
        await page.screenshot({ path: `${process.env.FLIQ_SHOTS}/${language}${viewport ? "-small" : ""}-${files.names[0]}.png` });
      }
      await page.close();
    }
  }
});
