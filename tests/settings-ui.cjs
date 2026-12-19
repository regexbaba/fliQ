// Optional browser regression test. Run with Node, Playwright and Chromium.
const { test } = require("node:test");
const assert = require("node:assert/strict");
const { pathToFileURL } = require("node:url");
const { resolve } = require("node:path");
const { chromium } = require("playwright");
const { map } = require("../assets/formats.json");

test("settings keep drafts during drag, locale preview and usage reset", async (t) => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 900, height: 700 } });
  page.setDefaultTimeout(5000);
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  await page.addInitScript(defaults => {
    const saved = { language: "en", jpeg_quality: 90, notifications: true, formats: {} };
    window.writes = [];
    window.__TAURI__ = { core: { invoke: async (command, args) => {
      switch (command) {
        case "get_state":
          return { defaults, config: saved, usage: { webp: { jpg: 5 } }, platform: "windows" };
        case "preview_language":
          return { "ui-title": args.language === "tr" ? "fliQ Ayarları" : "fliQ Settings" };
        case "clear_usage":
          if (window.failReset) throw new Error("Reset failed");
          return;
        case "save_config":
          window.writes.push(args.config);
          return { config: args.config };
        case "reregister_menu":
          window.writes.push(args.config);
          return { registered: 1, message: "Registered" };
        default:
          throw new Error(command);
      }
    } } };
  }, map);
  await page.goto(pathToFileURL(resolve(__dirname, "../fliq-settings/ui/index.html")).href);
  const row = target => page.locator('[data-target="' + target + '"]');
  const order = () => page.locator(".target-row").evaluateAll(nodes => nodes.map(n => n.dataset.target));
  await row("png").waitFor();
  await page.locator("#profile-add").click();
  const profile = page.locator(".profile-row");
  await profile.locator('[name="name"]').fill("Çeşme & Web");
  await profile.locator('[name="format"]').selectOption("png");
  assert.ok(await profile.locator('[name="quality"]').isDisabled());
  await profile.locator('[name="width"]').fill("0");
  await page.locator("#save-btn").click();
  assert.deepEqual(await page.evaluate(() => window.writes), []);
  await profile.locator('[name="width"]').fill("640");
  await page.locator("#jpeg-quality").press("ArrowLeft");
  await page.locator("#notifications").press("Space");
  await row("gif").locator("input").uncheck();
  // Exercise native drag events in both directions, including across a disabled row.
  await row("ico").locator(".drag-handle").dragTo(row("png"), { targetPosition: { x: 33, y: 3 } });
  assert.deepEqual(await order(), ["ico", "png", "jpg", "gif"]);
  await row("png").locator(".drag-handle").dragTo(row("jpg"), { targetPosition: { x: 33, y: 33 } });
  assert.deepEqual(await order(), ["ico", "jpg", "png", "gif"]);
  assert.equal(await page.locator(".is-dragging,.drop-before,.drop-after").count(), 0);
  await row("jpg").press("Alt+ArrowDown");
  assert.deepEqual(await order(), ["ico", "png", "jpg", "gif"]);
  await page.keyboard.press("Alt+ArrowUp");
  assert.deepEqual(await order(), ["ico", "jpg", "png", "gif"]);
  assert.equal(await page.evaluate(() => {
    const event = new DragEvent("drop", { bubbles: true, cancelable: true, dataTransfer: new DataTransfer() });
    document.querySelector(".target-row").dispatchEvent(event);
    return event.defaultPrevented;
  }), true);
  await page.locator('[data-lang="tr"]').click();
  assert.equal(await page.title(), "fliQ Ayarları");
  await page.evaluate(() => { window.failReset = true; });
  await page.locator("#clear-usage-btn").click();
  assert.equal(await page.locator("#status-text").textContent(), "Reset failed");
  assert.equal(await page.locator(".has-uses").count(), 1);
  await page.evaluate(() => { window.failReset = false; });
  await page.locator("#clear-usage-btn").click();
  assert.equal(await page.locator(".has-uses").count(), 0);
  assert.equal(await page.locator("#jpeg-quality").inputValue(), "89");
  assert.equal(await page.locator("#notifications").isChecked(), false);
  assert.equal(await row("gif").locator("input").isChecked(), false);
  assert.deepEqual(await order(), ["ico", "jpg", "png", "gif"]);
  assert.deepEqual(await page.evaluate(() => window.writes), []);
  await page.locator("#resize").fill("0%");
  await page.locator("#save-btn").click();
  assert.deepEqual(await page.evaluate(() => window.writes), []);
  await page.locator("#resize").fill("800×600");
  await page.locator("#pdf-pages").fill("5-2");
  await page.locator("#save-btn").click();
  assert.deepEqual(await page.evaluate(() => window.writes), []);
  await page.locator("#target-kb").fill("500");
  await page.locator("#video-quality").selectOption("high");
  await page.locator("#video-kb").fill("5000");
  await page.locator("#pdf-pages").fill("1, 3-5");
  await page.locator("#save-btn").click();
  await page.locator("#reregister-btn").click();
  const writes = await page.evaluate(() => window.writes);
  assert.equal(writes.length, 2);
  assert.match(writes[0].profiles[0].id, /^custom-[a-f0-9]{12}$/);
  assert.deepEqual(writes[0].profiles, [{ id: writes[0].profiles[0].id, name: "Çeşme & Web",
    width: 640, height: 1080, format: "png", quality: 100 }]);
  await profile.locator("button").click();
  await page.locator("#save-btn").click();
  assert.deepEqual(await page.evaluate(() => window.writes.at(-1).profiles), []);
  assert.equal(writes[0].resize, "800x600");
  assert.equal(writes[0].target_kb, 500);
  assert.equal(writes[0].video_quality, "high");
  assert.equal(writes[0].video_target_kb, 5000);
  assert.equal(writes[0].pdf_pages, "1,3-5");
  assert.deepEqual(writes[0], writes[1]);
  assert.deepEqual(writes[0].formats.webp, ["ico", "jpg", "png"]);
  assert.equal(writes[0].language, "tr");
  assert.equal(writes[0].jpeg_quality, 89);
  assert.equal(writes[0].notifications, false);
  assert.deepEqual(errors, []);
});
