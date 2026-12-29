// Optional browser regression test. Run with Node, Playwright and Chromium.
const { test } = require("node:test");
const assert = require("node:assert/strict");
const { pathToFileURL } = require("node:url");
const { resolve } = require("node:path");
const { chromium } = require("playwright");
const { map } = require("../assets/formats.json");

const UI_URL = pathToFileURL(resolve(__dirname, "../fliq-settings/ui/index.html")).href;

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
        case "update_state":
          return { current: "0.2.0", automatic: false, canInstall: false, due: false };
        case "get_state":
          return { defaults, config: saved, usage: { webp: { jpg: 5 } }, platform: "windows" };
        case "activity_list":
        case "dependency_status":
          return [];
        case "preview_language":
          return { "ui-title": args.language === "tr" ? "fliQ Ayarları" : "fliQ Settings" };
        case "preview_theme":
          (window.themes ??= []).push(args.theme);
          return;
        case "clear_usage":
          if (window.failReset) throw new Error("Reset failed");
          return;
        case "save_config":
          window.writes.push(args.config);
          return { config: args.config, menu: "updated" };
        case "reregister_menu":
          if (args !== undefined) throw new Error("unexpected reregister_menu args");
          window.reregistered = (window.reregistered || 0) + 1;
          return { registered: 1, message: "Registered" };
        default:
          throw new Error(command);
      }
    } } };
  }, map);
  await page.goto(UI_URL);
  const row = target => page.locator('[data-target="' + target + '"]');
  const order = () => page.locator(".target-row").evaluateAll(nodes => nodes.map(n => n.dataset.target));
  await page.locator("#jpeg-quality").waitFor();
  assert.equal(await page.locator("#platform-badge").count(), 0);
  await page.locator('a[href="#general"]').click();
  assert.equal(await page.locator("#performance-mode").inputValue(), "balanced");
  await page.locator("#performance-mode").selectOption("eco");
  await page.locator("#notifications").press("Space");
  // Dark is the default. A choice shows at once and is saved with the rest.
  const theme = name => page.locator(`[data-theme-choice="${name}"]`);
  assert.equal(await theme("dark").getAttribute("aria-pressed"), "true");
  await theme("light").click();
  assert.equal(await theme("light").getAttribute("aria-pressed"), "true");
  assert.equal(await theme("dark").getAttribute("aria-pressed"), "false");
  assert.deepEqual(await page.evaluate(() => window.themes), ["light"]);
  await page.locator('a[href="#conversion"]').click();
  await page.locator("#profile-add").click();
  const profile = page.locator(".profile-row");
  const background = page.locator("#jpeg-background");
  assert.equal(await background.inputValue(), "#ffffff");
  await background.fill("#123456");
  assert.equal(await page.locator("#jpeg-background-value").textContent(), "#123456");
  await page.locator("#jpeg-background-reset").click();
  assert.equal(await background.inputValue(), "#ffffff");
  await background.fill("#123456");
  const limit = profile.locator('[name="limit_kb"]');
  assert.equal(await limit.inputValue(), "");
  await limit.fill("500");
  await profile.locator('[name="name"]').fill("Çeşme & Web");
  await profile.locator('[name="format"]').selectOption("png");
  assert.ok(await profile.locator('[name="quality"]').isDisabled());
  await profile.locator('[name="width"]').fill("0");
  await page.locator("#save-btn").click();
  assert.deepEqual(await page.evaluate(() => window.writes), []);
  await profile.locator('[name="width"]').fill("640");
  await limit.fill("1000001");
  await page.locator("#save-btn").click();
  assert.deepEqual(await page.evaluate(() => window.writes), []);
  await limit.fill("500");
  await page.locator("#jpeg-quality").press("ArrowLeft");
  await page.locator('a[href="#menu"]').click();
  await row("png").waitFor();
  await row("gif").locator("input").uncheck();
  // Exercise native drag events in both directions, including across a disabled row.
  await row("ico").locator(".drag-handle").dragTo(row("png"), { targetPosition: { x: 33, y: 3 } });
  assert.deepEqual(await order(), ["ico", "png", "jpg", "gif", "pdf"]);
  await row("png").locator(".drag-handle").dragTo(row("jpg"), { targetPosition: { x: 33, y: 33 } });
  assert.deepEqual(await order(), ["ico", "jpg", "png", "gif", "pdf"]);
  assert.equal(await page.locator(".is-dragging,.drop-before,.drop-after").count(), 0);
  await row("jpg").press("Alt+ArrowDown");
  assert.deepEqual(await order(), ["ico", "png", "jpg", "gif", "pdf"]);
  await page.keyboard.press("Alt+ArrowUp");
  assert.deepEqual(await order(), ["ico", "jpg", "png", "gif", "pdf"]);
  assert.equal(await page.evaluate(() => {
    const event = new DragEvent("drop", { bubbles: true, cancelable: true, dataTransfer: new DataTransfer() });
    document.querySelector(".target-row").dispatchEvent(event);
    return event.defaultPrevented;
  }), true);
  await page.locator('a[href="#general"]').click();
  await page.locator('[data-lang="tr"]').click();
  assert.equal(await page.title(), "fliQ Ayarları");
  assert.equal(await page.locator("html").getAttribute("lang"), "tr");
  await page.locator('a[href="#menu"]').click();
  assert.equal(await row("ico").locator(".target-badge").innerText(), "ICO");
  assert.equal(await row("gif").locator(".target-badge").innerText(), "GIF");
  const search = page.locator("#ext-search");
  for (const query of [".İCO", "ICO", "ıco", "GİF"]) {
    await search.fill(query);
    const ext = query === "GİF" ? "gif" : "ico";
    await page.locator(`.ext-item[data-ext="${ext}"]`).click();
    assert.equal(await page.locator("#selected-ext-badge").innerText(), "." + ext.toUpperCase());
  }
  await search.fill("");
  await page.locator('.ext-item[data-ext="webp"]').click();
  await page.locator('a[href="#general"]').click();
  await page.locator('[data-lang="en"]').click();
  assert.equal(await page.locator("html").getAttribute("lang"), "en");
  await page.locator('[data-lang="tr"]').click();
  await page.locator('a[href="#menu"]').click();
  await page.evaluate(() => { window.failReset = true; });
  await page.locator("#clear-usage-btn").click();
  assert.equal(await page.locator("#status-text").textContent(), "Reset failed");
  assert.equal(await page.locator(".has-uses").count(), 1);
  await page.evaluate(() => { window.failReset = false; });
  await page.locator("#clear-usage-btn").click();
  assert.equal(await page.locator(".has-uses").count(), 0);
  assert.equal(await row("gif").locator("input").isChecked(), false);
  assert.deepEqual(await order(), ["ico", "jpg", "png", "gif", "pdf"]);
  await page.locator('a[href="#general"]').click();
  assert.equal(await page.locator("#notifications").isChecked(), false);
  await page.locator('a[href="#conversion"]').click();
  assert.equal(await page.locator("#jpeg-quality").inputValue(), "89");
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
  await page.locator("#save-btn:disabled").waitFor();
  await page.locator('a[href="#menu"]').click();
  await page.locator("#reregister-btn").click();
  await page.locator('#status-banner[data-tone="success"]').waitFor();
  const writes = await page.evaluate(() => window.writes);
  assert.equal(writes.length, 1);
  assert.equal(await page.evaluate(() => window.reregistered), 1);
  assert.match(writes[0].profiles[0].id, /^custom-[a-f0-9]{12}$/);
  assert.deepEqual(writes[0].profiles, [{ id: writes[0].profiles[0].id, name: "Çeşme & Web",
    width: 640, height: 1080, format: "png", quality: 100, limit_kb: 500 }]);
  await page.locator('a[href="#conversion"]').click();
  await profile.locator("button").click();
  await page.locator("#save-btn").click();
  await page.locator("#save-btn:disabled").waitFor();
  assert.deepEqual(await page.evaluate(() => window.writes.at(-1).profiles), []);
  assert.equal(writes[0].performance_mode, "eco");
  assert.equal(writes[0].resize, "800x600");
  assert.equal(writes[0].target_kb, 500);
  assert.equal(writes[0].video_quality, "high");
  assert.equal(writes[0].video_target_kb, 5000);
  assert.equal(writes[0].pdf_pages, "1,3-5");
  assert.deepEqual(writes[0].formats.webp, ["ico", "jpg", "png", "pdf"]);
  assert.equal(writes[0].language, "tr");
  assert.equal(writes[0].jpeg_quality, 89);
  assert.equal(writes[0].jpeg_background, "#123456");
  assert.equal(writes[0].notifications, false);
  assert.deepEqual(errors, []);
});

test("profile fields fit at 720 px in both languages", async t => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());
  for (const language of ["en", "tr"]) {
    const page = await browser.newPage({ viewport: { width: 720, height: 700 } });
    const locale = require("node:fs").readFileSync(resolve(__dirname, "../assets/locales", language, "main.ftl"), "utf8");
    const strings = Object.fromEntries([...locale.matchAll(/^(ui-profile-[\w-]+) = (.+)$/gm)].map(m => [m[1], m[2]]));
    await page.addInitScript(state => {
      window.__TAURI__ = { core: { invoke: async command => command === "get_state" ? state : [] } };
    }, { defaults: map, strings, config: { language }, platform: "windows" });
    await page.goto(UI_URL);
    await page.locator('a[href="#conversion"]').click();
    await page.locator("#profile-add").click();
    const row = page.locator(".profile-row");
    assert.equal(await row.locator('[data-i18n="ui-profile-limit"]').textContent(), strings["ui-profile-limit"]);
    assert.ok(await row.evaluate(r => r.scrollWidth <= r.clientWidth &&
      [...r.querySelectorAll("input, select, button")].every(e => e.getBoundingClientRect().right <= innerWidth)));
    await page.close();
  }
});

test("keyboard focus survives rebuilt lists, and high contrast and large text stay usable", async t => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 900, height: 700 } });
  page.setDefaultTimeout(5000);
  await page.addInitScript(defaults => {
    window.__TAURI__ = { core: { invoke: async (command, args) => {
      // A real call takes long enough for the browser to drop the focus.
      await new Promise(resolve => setTimeout(resolve, 60));
      if (command === "update_state") return { current: "0.2.0", automatic: false };
      if (command === "get_state") return { defaults, config: { language: "en",
        profiles: [{ id: "custom-1", name: "", format: "webp", width: 10, height: 10, quality: 80 }] }, platform: "windows" };
      if (command === "preview_language") return { "ui-up": "Yukarı taşı" };
      if (command === "save_config") return { config: args.config, menu: "updated" };
      if (command === "activity_list") return window.cleared ? [] : [{ id: "b", status: "completed",
        started: 1, total: 1, done: 1, shown: 1, entries: [{ id: "0", name: "a.webp",
          status: window.undone ? "undone" : "completed", canUndo: !window.undone }] }];
      if (command === "activity_undo") { if (window.fail) throw "x"; window.undone = true; return; }
      if (command === "activity_clear") { window.cleared = true; return; }
      return [];
    } } };
  }, map);
  await page.goto(UI_URL);
  const has = selector => page.waitForFunction(s => document.activeElement?.matches(s), selector);
  const press = key => page.keyboard.press(key);
  await page.locator('a[href="#menu"]').click();
  await page.locator('.ext-item[data-ext="webp"]').click();
  assert.equal(await page.locator('.ext-item[tabindex="0"]').count(), 1);
  assert.equal(await page.locator('#ext-list > :not([role="group"])').count(), 0);
  await press("End");
  const last = await page.locator(".ext-item").last().getAttribute("data-ext");
  await has(`.ext-item[data-ext="${last}"][aria-selected="true"][tabindex="0"]`);
  assert.equal(await page.locator("#selected-ext-badge").innerText(), "." + last.toUpperCase());
  await press("ArrowDown");
  await has(`[data-ext="${last}"]`);
  await press("Home");
  await press("ArrowDown");
  await has('[aria-selected="true"]');
  await page.locator('.ext-item[data-ext="webp"]').click();
  const rows = page.locator(".target-row");
  const target = await rows.nth(1).getAttribute("data-target");
  await rows.nth(1).locator(".target-check").focus();
  await press("Space");
  await has(`[data-target="${target}"] .target-check:not(:checked)`);
  await rows.nth(1).locator(".move-up").focus();
  await press("Enter");
  // The first row cannot move up, so the other arrow takes over.
  await has(`[data-target="${target}"] .move-down`);
  assert.equal(await rows.first().getAttribute("aria-label"), `${target.toUpperCase()} (1/${await rows.count()})`);
  await page.locator("#reset-ext-btn").press("Enter");
  await has(".target-row:first-child");
  await page.locator('a[href="#general"]').click();
  await page.locator('[data-lang="tr"]').press("Enter");
  await page.locator('html[lang="tr"]').waitFor();
  await has('[data-lang="tr"]');
  await page.locator('a[href="#menu"]').click();
  assert.match(await rows.nth(1).locator(".move-up").getAttribute("aria-label"), /^Yukarı taşı: [A-Z]+ \(2\//);
  await page.locator('a[href="#conversion"]').click();
  const name = page.locator('.profile-row [name="name"]');
  await name.fill("Kapak");
  assert.equal(await page.locator(".profile-row").getAttribute("aria-label"), "Kapak");
  await press("Control+s");
  await page.locator('#status-banner[data-tone="success"]').waitFor();
  await has('.profile-row [name="name"]');
  // Make another change so the single Save button is enabled, then save via keyboard.
  await page.locator("#jpeg-quality").press("ArrowLeft");
  await page.locator("#save-btn").press("Enter");
  await page.locator('#status-banner[data-tone="success"]').waitFor();
  await has('.nav-link[aria-current="page"]');
  await page.locator('a[href="#tools"]').click();
  await page.locator("#dep-refresh:enabled").press("Enter");
  await has("#dep-refresh:not(:disabled)");
  // Undo keeps its place after a failure, a success and a cleared history.
  await page.locator('a[href="#activity"]').click();
  await page.evaluate(() => { window.fail = true; });
  await page.locator(".activity-undo").press("Enter");
  await has(".activity-confirm");
  await press("Enter");
  await page.locator('.activity-notice[data-tone="error"]').waitFor();
  await has(".activity-undo");
  await page.evaluate(() => { window.fail = false; });
  await press("Enter");
  await press("Enter");
  await has(".activity-batch summary");
  await page.locator("#activity-refresh").press("Enter");
  await has("#activity-refresh:not(:disabled)");
  await page.locator("#activity-clear").press("Enter");
  await page.locator(".activity-empty").waitFor();
  await has("#activity-refresh");
  // Only the settings area scrolls, never the window around it.
  assert.ok(await page.evaluate(() => document.scrollingElement.scrollHeight <= innerHeight));
  await page.emulateMedia({ forcedColors: "active" });
  // Highlighted text needs its own colors, or a plain box covers it.
  for (const selector of ["#save-btn", '.nav-link[aria-current="page"]', '.ext-item[aria-selected="true"]', '[data-lang="tr"]']) {
    assert.equal(await page.locator(selector).evaluate(el => getComputedStyle(el).forcedColorAdjust), "none", selector);
  }
  await page.locator('a[href="#conversion"]').click();
  await page.locator("#jpeg-quality").focus();
  await press("ArrowLeft");
  assert.equal(await page.locator("#jpeg-quality").evaluate(el => getComputedStyle(el).outlineStyle), "solid");
  await page.emulateMedia({ forcedColors: "none" });
  // The smallest window at 200% leaves 360x200, and 640x400 at 200% leaves 320x200.
  for (const [width, height] of [[360, 280], [360, 200], [320, 200]]) {
    await page.setViewportSize({ width, height });
    assert.ok(await page.evaluate(() => {
      const root = document.scrollingElement;
      return root.scrollWidth <= innerWidth && root.scrollHeight > innerHeight;
    }), `${width}x${height}`);
    await page.locator("#save-btn").scrollIntoViewIfNeeded();
    const box = await page.locator("#save-btn").boundingBox();
    assert.ok(box.x >= 0 && box.x + box.width <= width && box.y + box.height <= height, `${width}x${height}`);
  }
});

test("optional tools verify on demand, recover from failures and keep drafts", async t => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 720, height: 560 }, colorScheme: "dark" });
  page.setDefaultTimeout(5000);
  await page.addInitScript(defaults => {
    window.calls = [];
    window.__TAURI__ = { core: { invoke: async (command, args) => {
      if (command === "update_state") return { current: "0.2.0", automatic: false };
      if (command === "dependency_progress") return null;
      window.calls.push([command, args]);
      if (command === "get_state") return { defaults, config: { jpeg_quality: 90 }, platform: "windows" };
      if (command === "activity_list") return [];
      if (command === "dependency_status") {
        if (window.offline) throw "failed";
        return [
          { id: "ffmpeg", status: window.installed ? "ready" : "missing", path: "C:/şehir/" + "a".repeat(90) },
          { id: "pdfium", status: "invalid", path: "C:/<broken>" }
        ];
      }
      if (command === "report_details") return { version: "0.2.0 (portable)", windows: "" };
      if (command === "install_dependency") {
        if (window.failure) throw window.failure;
        window.installed = true;
      }
    } } };
  }, map);
  await page.goto(UI_URL);
  await page.locator("#jpeg-quality").waitFor();
  const names = () => page.evaluate(() => window.calls.map(c => c[0]));
  await page.waitForFunction(() => window.calls.some(c => c[0] === "report_details"));
  // Opening Settings does not read the installed tools.
  assert.deepEqual(await names(), ["get_state", "activity_list", "report_details"]);
  await page.locator('a[href="#tools"]').click();
  const install = page.locator("#install-ffmpeg");
  const notice = page.locator("#dependencies [role=status]");
  await install.waitFor();
  assert.match(await install.textContent(), /80 MB/);
  const themes = [];
  for (const colorScheme of ["light", "dark"]) {
    await page.emulateMedia({ colorScheme });
    themes.push(await page.locator("body").evaluate(el => {
      const style = getComputedStyle(el);
      return [style.backgroundColor, style.color];
    }));
    const mark = page.locator(".brand > svg.brand-mark");
    assert.deepEqual(await mark.evaluate(el => {
      const style = getComputedStyle(el);
      return [style.backgroundColor, style.boxShadow, style.borderRadius];
    }), ["rgba(0, 0, 0, 0)", "none", "0px"]);
  }
  assert.notEqual(themes[0][0], themes[1][0]);
  assert.notEqual(themes[0][1], themes[1][1]);
  assert.equal(await page.locator("#install-pdfium").isVisible(), false);
  assert.equal(await page.locator("#dep-pdfium code").textContent(), "C:/<broken>");
  assert.deepEqual(await names(), ["get_state", "activity_list", "report_details", "dependency_status"]);
  await page.locator('a[href="#conversion"]').click();
  await page.locator("#jpeg-quality").press("ArrowLeft");
  await page.locator('a[href="#tools"]').click();
  assert.equal((await names()).filter(name => name === "dependency_status").length, 1);
  assert.equal(await page.locator("#dep-ffmpeg details").isVisible(), false);
  assert.equal(await page.locator("#dep-pdfium details").isVisible(), true);
  await page.evaluate(() => { window.failure = "cancelled"; });
  await install.click();
  assert.match(await notice.textContent(), /cancelled/);
  await page.evaluate(() => { window.failure = "network"; });
  await install.click();
  assert.match(await notice.textContent(), /failed/);
  await page.evaluate(() => { window.failure = null; });
  await install.click();
  await page.locator('#dep-ffmpeg[data-status="ready"]').waitFor();
  assert.equal(await install.isVisible(), false);
  assert.equal(await page.locator("#dep-ffmpeg details").isVisible(), true);
  await page.locator("#dep-ffmpeg summary").click();
  assert.ok(await page.locator("#app-main").evaluate(el => el.scrollWidth <= el.clientWidth));
  await page.evaluate(() => { window.offline = true; });
  await page.locator("#dep-refresh").click();
  assert.match(await notice.textContent(), /Could not check/);
  await page.evaluate(() => { window.offline = false; });
  await page.locator("#dep-refresh").click();
  assert.equal(await page.locator("#dep-ffmpeg .dep-status").textContent(), "Verified");
  await page.locator('a[href="#conversion"]').click();
  assert.equal(await page.locator("#jpeg-quality").inputValue(), "89");
  const calls = await page.evaluate(() => window.calls);
  assert.deepEqual(calls.filter(([c]) => c === "install_dependency").map(c => c[1].id), Array(3).fill("ffmpeg"));
  assert.ok(!calls.some(([c]) => c === "save_config"));
});

test("operation center polls visible batches, preserves confirmation and keeps running work", async t => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 720, height: 560 }, reducedMotion: "reduce" });
  page.setDefaultTimeout(6000);
  await page.addInitScript(defaults => {
    window.polls = 0;
    window.__TAURI__ = { core: { invoke: async (command, args) => {
      if (command === "get_state") return { defaults, config: { language: "en" }, platform: "windows" };
      if (command === "update_state") return { current: "0.2.0", automatic: false };
      if (command === "dependency_status") return [];
      if (command === "preview_language") return { "ui-activity-title": "İşlem merkezi",
        "ui-activity-help": "Nasıl çözülür?", "ui-activity-help-failed": "Sayfa açılamadı.",
        "ui-activity-cancelled": "İptal edildi", "ui-activity-cancelled-count": "iptal edildi",
        "ui-activity-interrupted": "Yarıda kaldı", "ui-activity-retry": "Bitmeyenleri yeniden dene", "ui-activity-retry-started": "Deneniyor.",
        "ui-activity-missing": "Dosya yerinde değil.", "ui-activity-show": "Göster",
        "ui-activity-retry-failed": "Başlatılamadı.", "ui-activity-stills": "yalnız ilk kare", "ui-activity-still": "Animasyon korunmadı.",
        "ui-activity-partials": "eksik", "ui-activity-partial": "Dosya eksik." };
      if (command === "activity_clear") { window.cleared = true; return; }
      if (command === "activity_retry") { if (window.offline) throw "x"; window.retried = args; return; }
      if (command === "activity_show") { (window.shown ??= []).push(args); if (window.offline) throw "x"; return; }
      if (command === "error_page") { window.opened = args; if (window.offline) throw "x"; return; }
      if (command !== "activity_list") throw new Error(command);
      window.polls++;
      const active = { id: "a", status: "running", started: Date.now(), total: 4,
        done: window.advanced ? 2 : 1, failed: 1, skipped: 0, entries: [
          { id: "0", name: "<img src=x>.webp", status: "failed", canUndo: false, detail: "file in use",
            messages: { en: "file in use", tr: "Dosya kullanımda" }, code: "FQ-103" }
        ] };
      return window.cleared ? [active] : [active, {
        id: "b", status: "completed", started: Date.now(), total: 3, done: 3,
        failed: 0, cancelled: 1, skipped: 0, stills: 1, partial: 1, retry: window.retried ? 0 : 2, entries: [
          { id: "0", name: "sample.webp", status: "completed", canUndo: true, detail: "sample.png", stills: 1, partial: 1,
            canShow: true, canShowOutput: true, sizes: [8400000, 998500] },
          { id: "1", name: "stopped.webp", status: "cancelled", canUndo: false, detail: "cancelled" },
          { id: "2", name: "lost.webp", status: "interrupted", canUndo: false, detail: "closed" }
        ]
      }];
    } } };
  }, map);
  await page.goto(UI_URL);
  await page.locator(".activity-batch").first().waitFor();
  await page.locator('a[href="#general"]').click();
  await page.locator('[data-lang="tr"]').click();
  await page.locator('a[href="#activity"]').click();
  await page.locator(".activity-batch").first().waitFor();
  assert.equal(await page.locator("#activity-title").textContent(), "İşlem merkezi");
  assert.equal(await page.locator("#activity img").count(), 0);
  const previous = page.locator(".activity-batch").last();
  // The count stays visible while the batch is closed.
  assert.equal(await previous.locator('.activity-count[data-tone="warning"]').innerText(), "1 yalnız ilk kare · 1 eksik");
  await previous.locator("summary").click();
  assert.equal(await previous.locator(".activity-warning").first().innerText(), "Animasyon korunmadı. Dosya eksik.");
  // Neither a cancelled nor an interrupted file is called a failure.
  assert.ok(await previous.locator('.activity-count[data-tone="failed"]').isHidden());
  assert.equal(await previous.locator('.activity-count[data-tone="skipped"]').first().innerText(), "1 iptal edildi");
  assert.deepEqual(await previous.locator(".activity-entry .activity-badge").allInnerTexts(), ["Completed", "İptal edildi", "Yarıda kaldı"]);
  const active = page.locator(".activity-batch").first();
  assert.ok(await active.locator('.activity-count[data-tone="warning"]').isHidden());
  assert.ok(await active.locator(".activity-warning").isHidden());
  // The reason follows the language. Records without translations keep their text.
  assert.equal(await active.locator(".activity-detail").first().innerText(), "Dosya kullanımda");
  // Sizes use the units and the decimal comma of the notification.
  assert.equal(await previous.locator(".activity-output").first().innerText(), "sample.png");
  assert.equal(await previous.locator(".activity-sizes").first().innerText(), "8,4 MB → 999 KB");
  assert.equal(await active.locator(".activity-sizes").textContent(), "");
  // Only a finished batch offers a retry, once, and focus stays in the batch.
  assert.ok(await active.locator(".activity-retry").isHidden());
  const retry = previous.locator(".activity-retry");
  assert.equal(await retry.innerText(), "Bitmeyenleri yeniden dene (2)");
  await page.evaluate(() => { window.offline = true; });
  await retry.click();
  await page.locator('.activity-notice[data-tone="error"]', { hasText: "Başlatılamadı." }).waitFor();
  await page.evaluate(() => { window.offline = false; });
  await retry.press("Enter");
  await page.locator('.activity-notice[data-tone="success"]', { hasText: "Deneniyor." }).waitFor();
  await retry.waitFor({ state: "hidden" });
  assert.deepEqual(await page.evaluate(() => window.retried), { batchId: "b" });
  assert.ok(await previous.locator("summary").evaluate(el => el === document.activeElement));
  // A failure links to its explanation, a success and older records do not.
  assert.equal(await previous.locator(".activity-help:visible").count(), 0);
  const help = active.locator(".activity-help");
  // Both names open the folder. Earlier results do not know where the file is.
  assert.ok(await active.locator(".activity-name").isDisabled());
  assert.equal(await previous.locator(".activity-name").first().getAttribute("title"), "Göster");
  await previous.locator(".activity-name").first().click();
  await previous.locator(".activity-output").first().click();
  assert.deepEqual(await page.evaluate(() => window.shown),
    [{ batchId: "b", entryId: "0", output: false }, { batchId: "b", entryId: "0", output: true }]);
  await page.evaluate(() => { window.offline = true; });
  await previous.locator(".activity-output").first().click();
  await page.locator('.activity-notice[data-tone="error"]', { hasText: "Dosya yerinde değil." }).waitFor();
  await page.evaluate(() => { window.offline = false; });
  // The pointer and the colour show that these can be clicked.
  for (const link of [help, previous.locator(".activity-name").first(), previous.locator(".activity-output").first()]) {
    const look = () => link.evaluate(el => [getComputedStyle(el).cursor, getComputedStyle(el).color]);
    await page.mouse.move(0, 0);
    const before = await look();
    await link.hover();
    const after = await look();
    assert.equal(after[0], "pointer");
    assert.notEqual(after[1], before[1]);
  }
  assert.equal(await help.innerText(), "FQ-103 · Nasıl çözülür?");
  await help.click();
  assert.deepEqual(await page.evaluate(() => window.opened), { language: "tr", code: "FQ-103" });
  await page.evaluate(() => { window.offline = true; });
  await help.click();
  await page.locator('.activity-notice[data-tone="error"]').waitFor();
  assert.equal(await page.locator(".activity-notice").innerText(), "Sayfa açılamadı.");
  await previous.locator(".activity-undo").click();
  await page.evaluate(() => { window.advanced = true; });
  await page.locator('.activity-progress[value="2"]').waitFor();
  assert.ok(await previous.locator(".activity-confirm").isVisible());
  await previous.locator(".activity-confirm").press("Escape");
  await page.locator("#activity-clear").click();
  await page.waitForFunction(() => document.querySelectorAll(".activity-batch").length === 1);
  assert.ok(await page.locator("#activity-clear").isDisabled());
  assert.ok(await page.locator("#app-main").evaluate(el => el.scrollWidth <= el.clientWidth));
  await page.locator('a[href="#general"]').click();
  await page.locator("#activity").waitFor({ state: "hidden" });
  const count = await page.evaluate(() => window.polls);
  await new Promise(resolve => setTimeout(resolve, 1300));
  assert.equal(await page.evaluate(() => window.polls), count);
});

test("updates respect opt-in, channels supplied by Rust, manual installs and confirmation", async t => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());
  for (const mode of ["manual", "automatic", "cached"]) {
    const page = await browser.newPage({ viewport: { width: 720, height: 560 }, reducedMotion: "reduce" });
    page.setDefaultTimeout(6000);
    await page.addInitScript(({ defaults, mode }) => {
      const preferences = { current: "1.0.0", automatic: mode !== "manual",
        canInstall: mode === "automatic", due: mode !== "cached",
        available: mode === "cached" ? "1.1.0" : null };
      window.calls = [];
      window.__TAURI__ = { core: { invoke: async (command, args) => {
        window.calls.push([command, args]);
        switch (command) {
          case "get_state": return { defaults, config: { language: "en", jpeg_quality: 90 }, platform: "windows" };
          case "dependency_status": case "activity_list": return [];
          case "update_state": return preferences;
          case "update_auto":
            if (window.failSave) throw "error";
            preferences.automatic = args.enabled;
            return preferences;
          case "update_check":
            if (window.offline) throw "offline";
            return "1.1.0";
          case "update_install": case "update_release": return;
          default: throw new Error(command);
        }
      } } };
    }, { defaults: map, mode });
    await page.goto(UI_URL);
    await page.locator("#jpeg-quality").press("ArrowLeft");
    await page.locator('a[href="#tools"]').click();
    await page.locator("#update-check:enabled").waitFor();
    const calls = name => page.evaluate(n => window.calls.filter(([cmd]) => cmd === n), name);
    assert.equal((await calls("update_check")).length, mode === "automatic" ? 1 : 0);
    if (mode === "manual") {
      await page.evaluate(() => { window.failSave = true; });
      await page.locator('label[for="update-auto"]').click();
      assert.equal(await page.locator("#update-auto").isChecked(), false);
      await page.evaluate(() => { window.failSave = false; window.offline = true; });
      await page.locator('label[for="update-auto"]').click();
      assert.equal(await page.locator("#update-auto").isChecked(), true);
      await page.locator("#update-check").click();
      await page.locator(".updates-status[data-tone=error]").waitFor();
      await page.evaluate(() => { window.offline = false; });
      await page.locator("#update-check").click();
    }
    assert.equal(await page.locator(".updates-next-version").textContent(), "1.1.0");
    assert.equal(await page.locator("#update-install").isVisible(), mode === "automatic");
    if (mode === "automatic") {
      await page.locator("#update-install").click();
      await page.locator("#update-confirm").press("Escape");
      assert.equal((await calls("update_install")).length, 0);
      await page.locator("#update-install").click();
      await page.locator("#update-confirm").click();
      assert.deepEqual(await calls("update_install"), [["update_install", { version: "1.1.0" }]]);
      await page.locator('.updates-status[data-tone="success"]').waitFor();
    } else {
      await page.locator(".updates-manual").waitFor();
      await page.locator("#update-release").click();
      assert.equal((await calls("update_release")).length, 1);
      assert.equal((await calls("update_install")).length, 0);
    }
    await page.locator('a[href="#conversion"]').click();
    assert.equal(await page.locator("#jpeg-quality").inputValue(), "89");
    assert.equal((await calls("save_config")).length, 0);
    assert.ok(await page.locator("#app-main").evaluate(el => el.scrollWidth <= el.clientWidth));
    await page.close();
  }
});

test("problem reports show their contents first and recover from errors", async t => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());
  for (const mode of ["ready", "unavailable", "linux"]) {
    const page = await browser.newPage({ viewport: { width: 720, height: 560 }, reducedMotion: "reduce" });
    page.setDefaultTimeout(6000);
    await page.addInitScript(({ defaults, mode }) => {
      window.calls = [];
      window.__TAURI__ = { core: { invoke: async (command, args) => {
        window.calls.push([command, args]);
        switch (command) {
          case "get_state": return { defaults, config: { language: "en" }, platform: mode === "linux" ? "linux" : "windows" };
          case "dependency_status": case "activity_list": return [];
          case "update_state": return { current: "1.0.0", automatic: false };
          case "preview_language": return { "ui-report-title": "Sorun bildir", "ui-report-error": "Form açılamadı" };
          case "report_details":
            if (mode === "unavailable") throw "error";
            return { version: "1.0.0 (portable)", windows: "Windows 11 24H2 (build 26100.1)" };
          case "report_open":
            if (window.offline) throw "error";
            return;
          default: throw new Error(command);
        }
      } } };
    }, { defaults: map, mode });
    await page.goto(UI_URL);
    await page.locator("#jpeg-quality").waitFor();
    const calls = () => page.evaluate(() => window.calls.filter(([c]) => c.startsWith("report_")));
    const open = page.locator("#report-open");
    if (mode === "linux") {
      assert.equal(await page.locator("#report").isVisible(), false);
      assert.equal(await page.locator('a[href="#tools"]').isVisible(), false);
      assert.equal(await page.locator('a[href="#activity"]').isVisible(), false);
      assert.deepEqual(await calls(), []);
    } else if (mode === "unavailable") {
      await page.locator('a[href="#tools"]').click();
      await page.locator("#report-details").filter({ hasText: "Could not open" }).waitFor();
      assert.ok(await open.isDisabled());
      await page.locator('a[href="#general"]').click();
      await page.locator('[data-lang="tr"]').click();
      await page.locator('a[href="#tools"]').click();
      await page.locator("#report-details").filter({ hasText: "Form açılamadı" }).waitFor();
    } else {
      await page.evaluate(() => { window.location.hash = "#report"; });
      await page.locator("#report-open:enabled").waitFor();
      const shown = "fliQ 1.0.0 (portable) · Windows 11 24H2 (build 26100.1)";
      assert.equal(await page.locator("#report-details").textContent(), shown);
      assert.equal((await calls()).length, 1);
      await page.evaluate(() => { window.offline = true; });
      await open.click();
      await page.locator('#status-banner[data-tone="error"]').waitFor();
      await page.evaluate(() => { window.offline = false; });
      await open.click();
      await page.locator('#status-banner[data-tone="idle"]').waitFor({ state: "attached" });
      assert.deepEqual((await calls()).map(([c]) => c), ["report_details", "report_open", "report_open"]);
      await page.locator('a[href="#general"]').click();
      await page.locator('[data-lang="tr"]').click();
      await page.locator('a[href="#tools"]').click();
      await page.locator("#heading-report").filter({ hasText: "Sorun bildir" }).waitFor();
      assert.equal(await page.locator("#report-details").textContent(), shown);
      assert.ok(await page.locator("#app-main").evaluate(el => el.scrollWidth <= el.clientWidth));
    }
    await page.close();
  }
});

test("the first page uses what the window hands over, a reload asks again", async t => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 900, height: 700 } });
  page.setDefaultTimeout(5000);
  await page.addInitScript(defaults => {
    const state = quality => ({ defaults, config: { language: "en", jpeg_quality: quality, formats: {} }, platform: "windows" });
    window.calls = [];
    window.__FLIQ_FIRST__ = { state: state(71), batches: [] };
    window.__TAURI__ = { core: { invoke: async command => {
      window.calls.push(command);
      return command === "get_state" ? state(72) : command === "activity_list" ? [] : {};
    } } };
  }, map);
  await page.goto(UI_URL);
  await page.locator("#jpeg-quality").waitFor();
  assert.equal(await page.locator("#jpeg-quality").inputValue(), "71");
  assert.ok(!(await page.evaluate(() => window.calls)).includes("get_state"));
  // The local font files load. Everything else would fall back silently.
  for (const font of ["400 13px 'DM Sans'", "500 13px 'DM Sans'", "600 13px 'DM Sans'", "400 13px Sora"]) {
    assert.equal(await page.evaluate(f => document.fonts.load(f, "ığşĞİŞ").then(list => list.length), font), 1, font);
  }
  assert.deepEqual(await page.evaluate(() => [...new Set([...document.querySelectorAll("body *")]
    .map(el => getComputedStyle(el).fontFamily.split(",")[0].replace(/"/g, "")))].sort()), ["DM Sans", "Sora"]);
  await page.reload();
  await page.locator("#jpeg-quality").waitFor();
  assert.equal(await page.locator("#jpeg-quality").inputValue(), "72");
});

test("operation center only mounts expanded rows and refreshes them from the latest snapshot", async t => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());
  const page = await browser.newPage();
  page.setDefaultTimeout(5000);
  await page.setContent('<section id="activity"></section>');
  await page.addScriptTag({ path: resolve(__dirname, "../fliq-settings/ui/activity.js") });
  await page.evaluate(() => {
    window.revision = 1;
    window.initActivity(document.querySelector("#activity"), async () =>
      Array.from({ length: 20 }, (_, i) => ({
        id: String(i), status: "completed", done: 100, total: 100,
        entries: Array.from({ length: 100 }, (_, j) => ({
          id: String(j), status: "completed", name: "file-" + j, canUndo: true,
          detail: "result-" + window.revision
        }))
      })), key => key);
  });
  const batches = page.locator(".activity-batch");
  await batches.last().waitFor();
  assert.equal(await batches.count(), 20);
  assert.equal(await page.locator(".activity-entry").count(), 100);
  const second = batches.nth(1);
  await page.evaluate(() => { window.revision++; });
  await page.locator("#activity-refresh").click();
  await second.locator("summary").click();
  await second.locator(".activity-entry").last().waitFor();
  assert.match(await second.locator(".activity-entry").first().innerText(), /result-2/);
  await second.locator("summary").click();
  await second.locator(".activity-entry").first().waitFor({ state: "detached" });
  assert.equal(await page.locator(".activity-entry").count(), 100);
});

test("visibility changes do not duplicate a pending operation history request", async t => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());
  const page = await browser.newPage();
  await page.setContent('<section id="activity"></section>');
  await page.addScriptTag({ path: resolve(__dirname, "../fliq-settings/ui/activity.js") });
  const requests = await page.evaluate(() => {
    let count = 0;
    const pending = new Promise(resolve => { window.finishLoad = resolve; });
    window.initActivity(document.querySelector("#activity"), () => {
      count++;
      return pending;
    }, key => key);
    document.dispatchEvent(new Event("visibilitychange"));
    document.dispatchEvent(new Event("visibilitychange"));
    return count;
  });
  assert.equal(requests, 1);
  await page.evaluate(() => window.finishLoad([{ id: "a", status: "running", total: 2, done: 1 }]));
  await page.locator('.activity-progress[value="1"]').waitFor({ timeout: 3000 });
});

test("views open on Operations when populated, Conversion when empty, and handle live hashes", async t => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());

  const openWith = async (batches, hash = "") => {
    const page = await browser.newPage({ viewport: { width: 900, height: 700 } });
    page.setDefaultTimeout(5000);
    await page.addInitScript(({ defaults, batches }) => {
      window.__TAURI__ = { core: { invoke: async (command) => {
        if (command === "get_state") return { defaults, config: { language: "en" }, platform: "windows" };
        if (command === "activity_list") return batches;
        if (command === "update_state") return { current: "0.3.0", automatic: false };
        if (command === "dependency_status") return [];
        if (command === "report_details") return { version: "0.3.0", windows: "Windows 11" };
        return [];
      } } };
    }, { defaults: map, batches });
    await page.goto(UI_URL + hash);
    return page;
  };

  // Empty operations opens on Conversion and never mentions config.toml.
  const emptyPage = await openWith([]);
  await emptyPage.locator('#view-conversion:not([hidden])').waitFor();
  assert.equal(await emptyPage.locator('.nav-link[aria-current="page"]').getAttribute("data-view"), "conversion");
  assert.equal(await emptyPage.locator(".view:not([hidden])").count(), 1);
  assert.match(await emptyPage.locator("#app-subtitle").textContent(), /this computer/i);
  assert.ok(!/config\.toml/i.test(await emptyPage.locator("body").textContent()));

  // General view keeps max threads inside a closed Advanced details element.
  await emptyPage.locator('a[href="#general"]').click();
  assert.equal(await emptyPage.locator('.nav-link[aria-current="page"]').getAttribute("data-view"), "general");
  assert.equal(await emptyPage.locator("#advanced-details").evaluate(el => el.open), false);
  assert.equal(await emptyPage.locator("#max-threads").isVisible(), false);
  await emptyPage.locator("#advanced-details > summary").click();
  assert.equal(await emptyPage.locator("#max-threads").isVisible(), true);

  // Hash links arriving while open switch views cleanly.
  await emptyPage.evaluate(() => { window.location.hash = "#activity"; });
  await emptyPage.locator('#view-operations:not([hidden])').waitFor();
  assert.equal(await emptyPage.locator('.nav-link[aria-current="page"]').getAttribute("data-view"), "operations");
  await emptyPage.evaluate(() => { window.location.hash = "#updates"; });
  await emptyPage.locator('#view-tools:not([hidden])').waitFor();
  assert.equal(await emptyPage.locator('.nav-link[aria-current="page"]').getAttribute("data-view"), "tools");
  await emptyPage.evaluate(() => { window.location.hash = "#section-formats"; });
  await emptyPage.locator('#view-menu:not([hidden])').waitFor();
  assert.equal(await emptyPage.locator('.nav-link[aria-current="page"]').getAttribute("data-view"), "menu");
  await emptyPage.close();

  // Populated operations opens directly on Operations with no inner scroll areas and shows truncation note.
  const populated = [
    {
      id: "big", status: "completed", started: Date.now(), total: 250, done: 250, shown: 100, failed: 3, skipped: 0,
      entries: [{ id: "0", name: "broken.png", status: "failed", canUndo: false, detail: "bad header" }]
    },
    {
      id: "small", status: "completed", started: Date.now(), total: 1, done: 1, shown: 1, failed: 0, skipped: 0,
      entries: [{ id: "0", name: "ok.png", status: "completed", canUndo: false, detail: "ok.jpg" }]
    }
  ];
  const opsPage = await openWith(populated);
  await opsPage.locator('#view-operations:not([hidden])').waitFor();
  assert.equal(await opsPage.locator('.nav-link[aria-current="page"]').getAttribute("data-view"), "operations");
  assert.equal(await opsPage.locator(".view:not([hidden])").count(), 1);
  const scrollStyles = await opsPage.evaluate(() => {
    const list = getComputedStyle(document.querySelector(".activity-list"));
    const entries = getComputedStyle(document.querySelector(".activity-entries"));
    return [list.overflowY, list.maxHeight, entries.overflowY, entries.maxHeight];
  });
  assert.deepEqual(scrollStyles, ["visible", "none", "visible", "none"]);
  const bigBatch = opsPage.locator('.activity-batch[data-batch-id="big"]');
  await bigBatch.locator(".activity-truncated").waitFor({ state: "visible" });
  assert.match(await bigBatch.locator(".activity-truncated").textContent(), /100.*250.*unfinished/i);
  const smallBatch = opsPage.locator('.activity-batch[data-batch-id="small"]');
  await smallBatch.locator("summary").click();
  assert.equal(await smallBatch.locator(".activity-truncated").isVisible(), false);
  await opsPage.close();

  // Opening with an explicit hash overrides default Operations start view.
  const hashPage = await openWith(populated, "#updates");
  await hashPage.locator('#view-tools:not([hidden])').waitFor();
  assert.equal(await hashPage.locator('.nav-link[aria-current="page"]').getAttribute("data-view"), "tools");
  await hashPage.close();
});

test("single save tracks unsaved changes, beforeunload, Ctrl+S and every menu result", async t => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 900, height: 700 } });
  page.setDefaultTimeout(5000);
  await page.addInitScript(defaults => {
    window.menuMode = "updated";
    window.saveCalls = 0;
    window.reregisterCalls = 0;
    window.__TAURI__ = { core: { invoke: async (command, args) => {
      if (command === "get_state") return { defaults, config: { language: "en", jpeg_quality: 90 }, platform: "windows" };
      if (command === "activity_list" || command === "dependency_status") return [];
      if (command === "update_state") return { current: "0.3.0", automatic: false };
      if (command === "report_details") return { version: "0.3.0", windows: "Windows 11" };
      if (command === "save_config") {
        window.saveCalls++;
        return { config: args.config, menu: window.menuMode };
      }
      if (command === "reregister_menu") {
        window.reregisterCalls++;
        return { registered: 12, message: "Context menu updated (12)" };
      }
      throw new Error(command);
    } } };
  }, map);
  await page.goto(UI_URL);
  await page.locator("#jpeg-quality").waitFor();

  // Initially clean: Save disabled, unsaved text hidden, Ctrl+S does nothing, beforeunload not cancelled.
  assert.equal(await page.locator("#save-btn").isDisabled(), true);
  assert.equal(await page.locator("#unsaved-indicator").isVisible(), false);
  await page.keyboard.press("Control+s");
  assert.equal(await page.evaluate(() => window.saveCalls), 0);
  const beforeClean = await page.evaluate(() => {
    const e = new Event("beforeunload", { cancelable: true });
    window.dispatchEvent(e);
    return e.defaultPrevented;
  });
  assert.equal(beforeClean, false);

  // Editing marks dirty and enables Save and beforeunload warning; reverting clears it.
  await page.locator("#jpeg-quality").press("ArrowLeft");
  assert.equal(await page.locator("#save-btn").isDisabled(), false);
  assert.equal(await page.locator("#unsaved-indicator").isVisible(), true);
  const beforeDirty = await page.evaluate(() => {
    const e = new Event("beforeunload", { cancelable: true });
    window.dispatchEvent(e);
    return e.defaultPrevented;
  });
  assert.equal(beforeDirty, true);
  await page.locator("#jpeg-quality").press("ArrowRight");
  assert.equal(await page.locator("#save-btn").isDisabled(), true);
  assert.equal(await page.locator("#unsaved-indicator").isVisible(), false);

  // Exercise each menu result returned by save_config.
  for (const [mode, tone, pattern] of [
    ["updated", "success", /menu updated/i],
    ["unchanged", "success", /no changes/i],
    ["none", "success", /not installed/i],
    ["failed", "error", /could not be updated/i]
  ]) {
    await page.evaluate(m => { window.menuMode = m; }, mode);
    await page.locator("#jpeg-quality").press("ArrowLeft");
    await page.locator("#save-btn").click();
    await page.locator("#save-btn:disabled").waitFor();
    await page.locator(`#status-banner[data-tone="${tone}"]`).waitFor();
    assert.match(await page.locator("#status-text").textContent(), pattern);
    assert.equal(await page.locator("#save-btn").isDisabled(), true);
    assert.equal(await page.locator("#unsaved-indicator").isVisible(), false);
    assert.equal(await page.locator("#status-retry-btn").isVisible(), mode === "failed");
  }

  // Retrying after menu="failed" invokes reregister_menu and clears the retry button.
  await page.locator("#status-retry-btn").click();
  await page.locator('#status-banner[data-tone="success"]').waitFor();
  assert.equal(await page.locator("#status-retry-btn").isVisible(), false);
  assert.equal(await page.evaluate(() => window.reregisterCalls), 1);
  assert.equal(await page.evaluate(() => window.saveCalls), 4);
});

test("size fields accept and format KB and MB including Turkish decimals", async t => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 900, height: 700 } });
  page.setDefaultTimeout(5000);
  await page.addInitScript(defaults => {
    window.saved = [];
    window.__TAURI__ = { core: { invoke: async (command, args) => {
      if (command === "get_state") {
        return { defaults, config: { language: "en", target_kb: 1500, video_target_kb: 25000 }, platform: "windows" };
      }
      if (command === "activity_list" || command === "dependency_status") return [];
      if (command === "update_state") return { current: "0.3.0", automatic: false };
      if (command === "report_details") return { version: "0.3.0", windows: "Windows 11" };
      if (command === "preview_language") return {};
      if (command === "save_config") {
        window.saved.push(args.config);
        return { config: args.config, menu: "unchanged" };
      }
      throw new Error(command);
    } } };
  }, map);
  await page.goto(UI_URL);
  await page.locator("#target-kb").waitFor();

  assert.equal(await page.locator("#target-kb").inputValue(), "1.5 MB");
  assert.equal(await page.locator("#video-kb").inputValue(), "25 MB");

  // Switching to Turkish formats decimal MB with a comma.
  await page.locator('a[href="#general"]').click();
  await page.locator('[data-lang="tr"]').click();
  await page.locator('a[href="#conversion"]').click();
  assert.equal(await page.locator("#target-kb").inputValue(), "1,5 MB");
  assert.equal(await page.locator("#video-kb").inputValue(), "25 MB");

  // Reject invalid sizes without calling save_config.
  await page.locator("#target-kb").fill("0 MB");
  await page.locator("#save-btn").click();
  await page.locator('#status-banner[data-tone="error"]').waitFor();
  assert.equal(await page.evaluate(() => window.saved.length), 0);

  await page.locator("#target-kb").fill("500 KB");
  await page.locator("#video-kb").fill("1,5 MB");
  await page.locator("#save-btn").click();
  await page.locator("#save-btn:disabled").waitFor();
  await page.locator('#status-banner[data-tone="success"]').waitFor();
  const first = await page.evaluate(() => window.saved.at(-1));
  assert.equal(first.target_kb, 500);
  assert.equal(first.video_target_kb, 1500);
  assert.equal(await page.locator("#target-kb").inputValue(), "500 KB");
  assert.equal(await page.locator("#video-kb").inputValue(), "1,5 MB");

  // Accept fractional MB and plain KB integers and normalize display.
  await page.locator("#target-kb").fill("0,5 MB");
  await page.locator("#video-kb").fill("1000");
  await page.locator("#save-btn").click();
  await page.locator("#save-btn:disabled").waitFor();
  await page.locator('#status-banner[data-tone="success"]').waitFor();
  const second = await page.evaluate(() => window.saved.at(-1));
  assert.equal(second.target_kb, 500);
  assert.equal(second.video_target_kb, 1000);
  assert.equal(await page.locator("#video-kb").inputValue(), "1 MB");
});

test("optional tools poll dependency_progress and show download sizes on Install buttons", async t => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 900, height: 700 } });
  page.setDefaultTimeout(6000);
  await page.addInitScript(defaults => {
    window.progress = null;
    window.progressPolls = 0;
    window.installed = false;
    window.__TAURI__ = { core: { invoke: async (command) => {
      if (command === "get_state") return { defaults, config: { language: "en" }, platform: "windows" };
      if (command === "activity_list") return [];
      if (command === "update_state") return { current: "0.3.0", automatic: false };
      if (command === "report_details") return { version: "0.3.0", windows: "Windows 11" };
      if (command === "dependency_status") {
        return [
          { id: "ffmpeg", status: window.installed ? "ready" : "missing", path: "C:/tools/ffmpeg" },
          { id: "pdfium", status: "missing", path: "C:/tools/pdfium" }
        ];
      }
      if (command === "dependency_progress") {
        window.progressPolls++;
        return window.progress;
      }
      if (command === "install_dependency") {
        return new Promise(resolve => { window.finishInstall = () => { window.installed = true; resolve(); }; });
      }
      throw new Error(command);
    } } };
  }, map);
  await page.goto(UI_URL);
  await page.locator('a[href="#tools"]').click();
  await page.locator("#install-ffmpeg").waitFor();

  assert.match(await page.locator("#install-ffmpeg").textContent(), /80 MB/);
  assert.match(await page.locator("#install-pdfium").textContent(), /4 MB/);

  await page.locator("#install-ffmpeg").click();
  const rowProgress = page.locator("#dep-progress-ffmpeg");
  const text = rowProgress.locator(".dep-progress-text");
  const bar = rowProgress.locator(".dep-progress-bar");
  await rowProgress.waitFor({ state: "visible" });
  assert.ok(!/notification|approve/i.test(await page.locator("#dependencies [role=status]").textContent()));

  await page.evaluate(() => { window.progress = { id: "ffmpeg", stage: "download", done: 20000000, total: 80000000 }; });
  await text.filter({ hasText: "20 MB / 80 MB" }).waitFor();
  assert.equal(await bar.getAttribute("value"), "20000000");
  assert.equal(await bar.getAttribute("max"), "80000000");

  await page.evaluate(() => { window.progress = { id: "ffmpeg", stage: "verify", done: 1, total: 2 }; });
  await text.filter({ hasText: /Verifying.*50%/ }).waitFor();

  await page.evaluate(() => { window.progress = { id: "ffmpeg", stage: "unpack", done: 3, total: 4 }; });
  await text.filter({ hasText: /Unpacking.*75%/ }).waitFor();

  await page.evaluate(() => window.finishInstall());
  await page.locator('#dep-ffmpeg[data-status="ready"]').waitFor();
  assert.equal(await rowProgress.isVisible(), false);
  const pollsAfter = await page.evaluate(() => window.progressPolls);
  await new Promise(resolve => setTimeout(resolve, 350));
  assert.equal(await page.evaluate(() => window.progressPolls), pollsAfter);
});

test("a whole selection can be undone after one confirmation", async t => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 720, height: 560 }, reducedMotion: "reduce" });
  page.setDefaultTimeout(6000);
  await page.addInitScript(defaults => {
    window.undone = [];
    window.__TAURI__ = { core: { invoke: async (command, args) => {
      if (command === "get_state") return { defaults, config: { language: "en" }, platform: "windows" };
      if (command === "update_state") return { current: "0.3.0", automatic: false };
      if (command === "activity_undo") {
        if (args.entryId === "1" && !window.unlocked) throw "in use";
        window.undone.push(args.entryId);
        return;
      }
      if (command !== "activity_list") return [];
      const entry = id => ({ id, name: id + ".webp", status: window.undone.includes(id) ? "undone" : "completed",
        canUndo: !window.undone.includes(id) });
      return [{ id: "a", status: "running", started: 2, total: 3, done: 2, entries: [entry("8"), entry("9")] },
        { id: "b", status: "completed", started: 1, total: 4, done: 4, failed: 1,
          entries: [entry("0"), entry("1"), entry("2"), { id: "3", name: "x.webp", status: "failed" }] }];
    } } };
  }, map);
  await page.goto(UI_URL);
  const batch = page.locator(".activity-batch").last();
  await page.locator(".activity-batch").first().waitFor();
  // Work in progress keeps running, so its results are not offered yet.
  assert.ok(await page.locator(".activity-batch").first().locator(".activity-undo-all").isHidden());
  assert.ok(await batch.locator(".activity-progress").isHidden());
  await batch.locator("summary").click();
  const start = batch.locator(".activity-undo-all");
  assert.equal(await start.textContent(), "Undo all listed (3)");
  await start.click();
  await page.keyboard.press("Escape");
  assert.ok(await start.evaluate(node => node === document.activeElement));
  await start.click();
  assert.deepEqual(await page.evaluate(() => window.undone), []);
  await batch.locator(".activity-confirm-all").click();
  // One failure does not stop the others and stays available.
  await page.locator('.activity-notice[data-tone="error"]').waitFor();
  assert.deepEqual(await page.evaluate(() => window.undone), ["0", "2"]);
  assert.ok(await start.isHidden());
  await page.evaluate(() => { window.unlocked = true; });
  await batch.locator(".activity-undo").click();
  await batch.locator(".activity-confirm").click();
  await page.locator('.activity-notice[data-tone="success"]').waitFor();
  assert.deepEqual(await page.evaluate(() => window.undone), ["0", "2", "1"]);
});

test("validation jumps to the invalid field from another view and repair keeps drafts unsaved", async t => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 900, height: 700 } });
  page.setDefaultTimeout(5000);
  await page.addInitScript(defaults => {
    window.saveCalls = 0;
    window.reregisterCalls = [];
    window.__TAURI__ = { core: { invoke: async (command, args) => {
      if (command === "get_state") return { defaults, config: { language: "en", jpeg_quality: 90 }, platform: "windows" };
      if (command === "activity_list" || command === "dependency_status") return [];
      if (command === "update_state") return { current: "0.3.0", automatic: false };
      if (command === "report_details") return { version: "0.3.0", windows: "Windows 11" };
      if (command === "save_config") {
        window.saveCalls++;
        return { config: args.config, menu: "updated" };
      }
      if (command === "reregister_menu") {
        window.reregisterCalls.push(args);
        return { registered: 12, message: "Right-click menu updated (12)" };
      }
      throw new Error(command);
    } } };
  }, map);
  await page.goto(UI_URL);
  await page.locator("#resize").waitFor();

  // Invalid resize jumps back from General, marks aria-invalid, focuses it, and clears on input.
  await page.locator("#resize").fill("0%");
  await page.locator('a[href="#general"]').click();
  await page.locator("#save-btn").click();
  await page.locator('#view-conversion:not([hidden])').waitFor();
  assert.equal(await page.locator('.nav-link[aria-current="page"]').getAttribute("data-view"), "conversion");
  assert.equal(await page.locator("#resize").getAttribute("aria-invalid"), "true");
  assert.equal(await page.evaluate(() => document.activeElement?.id), "resize");
  const resizeMsg = await page.locator("#status-text").textContent();
  assert.match(resizeMsg, /65535/);
  assert.ok(!/1000 MB/.test(resizeMsg));
  await page.locator("#resize").fill("1920x1080");
  assert.equal(await page.locator("#resize").getAttribute("aria-invalid"), null);

  // Invalid image size limit shows its own message and jumps back from Menu.
  await page.locator("#target-kb").fill("0 MB");
  await page.locator('a[href="#menu"]').click();
  await page.locator("#save-btn").click();
  await page.locator('#view-conversion:not([hidden])').waitFor();
  assert.equal(await page.locator("#target-kb").getAttribute("aria-invalid"), "true");
  assert.equal(await page.evaluate(() => document.activeElement?.id), "target-kb");
  assert.match(await page.locator("#status-text").textContent(), /image size limit.*1000 MB/i);
  assert.equal(await page.evaluate(() => window.saveCalls), 0);

  // Repair registers the saved config without validating or clearing unsaved edits.
  await page.locator("#jpeg-quality").press("ArrowLeft");
  await page.locator('a[href="#menu"]').click();
  await page.locator("#reregister-btn").click();
  await page.locator('#status-banner[data-tone="success"]').waitFor();
  assert.deepEqual(await page.evaluate(() => window.reregisterCalls), [undefined]);
  assert.equal(await page.evaluate(() => window.saveCalls), 0);
  assert.equal(await page.locator("#save-btn").isDisabled(), false);
  assert.equal(await page.locator("#unsaved-indicator").isVisible(), true);
  await page.locator('a[href="#conversion"]').click();
  assert.equal(await page.locator("#target-kb").inputValue(), "0 MB");
  assert.equal(await page.locator("#jpeg-quality").inputValue(), "89");
});

test("reset to default enables on any customization and restores unchecked targets", async t => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 900, height: 700 } });
  page.setDefaultTimeout(5000);
  await page.addInitScript(defaults => {
    window.__TAURI__ = { core: { invoke: async (command) => {
      if (command === "get_state") return { defaults, config: { language: "en" }, platform: "windows" };
      if (command === "activity_list" || command === "dependency_status") return [];
      if (command === "update_state") return { current: "0.3.0", automatic: false };
      if (command === "report_details") return { version: "0.3.0", windows: "Windows 11" };
      return [];
    } } };
  }, map);
  await page.goto(UI_URL);
  await page.locator('a[href="#menu"]').click();
  await page.locator('.ext-item[data-ext="webp"]').click();
  const reset = page.locator("#reset-ext-btn");
  const row = target => page.locator('[data-target="' + target + '"]');
  const order = () => page.locator(".target-row").evaluateAll(nodes => nodes.map(n => n.dataset.target));

  assert.equal(await reset.isDisabled(), true);
  // Unchecking the last target keeps row order identical but still enables Reset to default.
  await row("pdf").locator(".target-check").uncheck();
  assert.equal(await reset.isDisabled(), false);
  assert.equal(await page.locator('.ext-item[data-ext="webp"] .custom-dot').count(), 1);
  await row("jpg").locator(".target-check").uncheck();
  await row("pdf").locator(".move-up").click();

  await reset.click();
  assert.deepEqual(await order(), ["png", "jpg", "gif", "ico", "pdf"]);
  for (const target of ["png", "jpg", "gif", "ico", "pdf"]) {
    assert.equal(await row(target).locator(".target-check").isChecked(), true, target);
  }
  assert.equal(await page.locator('.ext-item[data-ext="webp"] .custom-dot').count(), 0);
  assert.equal(await reset.isDisabled(), true);
  assert.equal(await page.evaluate(() => document.activeElement?.matches(".target-row:first-child")), true);
});

test("customized users keep order and hidden targets while new targets appear at the end", async t => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 900, height: 700 } });
  page.setDefaultTimeout(5000);
  await page.addInitScript(defaults => {
    window.writes = [];
    window.__TAURI__ = { core: { invoke: async (command, args) => {
      if (command === "get_state") {
        return {
          defaults,
          config: { language: "en", formats: { webp: ["ico", "png"], heic: ["jpg"] } },
          platform: "windows"
        };
      }
      if (command === "activity_list" || command === "dependency_status") return [];
      if (command === "update_state") return { current: "0.3.0", automatic: false };
      if (command === "report_details") return { version: "0.3.0", windows: "Windows 11" };
      if (command === "save_config") {
        window.writes.push(args.config);
        return { config: args.config, menu: "updated" };
      }
      throw new Error(command);
    } } };
  }, map);
  await page.goto(UI_URL);
  await page.locator("#resize-hint").waitFor();
  assert.match(await page.locator("#resize-hint").textContent(), /HEIC/);
  assert.match(await page.locator("#target-hint").textContent(), /HEIC/);
  assert.match(await page.locator('[data-i18n="ui-profile-hint"]').textContent(), /HEIC/);

  await page.locator('a[href="#menu"]').click();
  const row = target => page.locator('[data-target="' + target + '"]');
  const order = () => page.locator(".target-row").evaluateAll(nodes => nodes.map(n => n.dataset.target));

  await page.locator('.ext-item[data-ext="webp"]').click();
  assert.deepEqual(await order(), ["ico", "png", "jpg", "gif", "pdf"]);
  assert.equal(await row("ico").locator(".target-check").isChecked(), true);
  assert.equal(await row("png").locator(".target-check").isChecked(), true);
  assert.equal(await row("jpg").locator(".target-check").isChecked(), false);
  assert.equal(await row("gif").locator(".target-check").isChecked(), false);
  assert.equal(await row("pdf").locator(".target-check").isChecked(), false);

  await row("pdf").locator(".target-check").check();
  await page.locator('.ext-item[data-ext="heic"]').click();
  assert.deepEqual(await order(), ["jpg", "png", "webp", "pdf"]);
  assert.equal(await row("jpg").locator(".target-check").isChecked(), true);
  for (const target of ["png", "webp", "pdf"]) {
    assert.equal(await row(target).locator(".target-check").isChecked(), false, target);
  }
  const actions = await page.locator("#selected-ext-actions .action-chip").allTextContents();
  assert.deepEqual(actions, ["resize", "resize-window", "fit-size", "combine", "extract-text", "custom"]);

  await page.locator("#save-btn").click();
  await page.locator("#save-btn:disabled").waitFor();
  const saved = await page.evaluate(() => window.writes.at(-1));
  assert.deepEqual(saved.formats.webp, ["ico", "png", "pdf"]);
  assert.deepEqual(saved.formats.heic, ["jpg"]);
});

test("unused actions can leave the right-click menu", async t => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());
  const open = async (platform, hidden) => {
    const page = await browser.newPage({ viewport: { width: 900, height: 700 } });
    page.setDefaultTimeout(5000);
    await page.addInitScript(({ defaults, platform, hidden }) => {
      window.writes = [];
      window.__TAURI__ = { core: { invoke: async (command, args) => {
        if (command === "get_state") {
          return { defaults, config: { language: "en", hidden_actions: hidden }, platform };
        }
        if (command === "activity_list" || command === "dependency_status") return [];
        if (command === "update_state") return { current: "0.3.0", automatic: false };
        if (command === "report_details") return { version: "0.3.0", windows: "Windows 11" };
        if (command === "save_config") {
          window.writes.push(args.config);
          return { config: args.config, menu: "updated" };
        }
        throw new Error(command);
      } } };
    }, { defaults: map, platform, hidden });
    await page.goto(UI_URL + "#menu");
    await page.locator("#action-compress").waitFor();
    return page;
  };

  const page = await open("windows", undefined);
  const boxes = () => page.locator("#action-groups input").evaluateAll(all => all.map(box => box.id.slice(7)));
  const offered = [...new Set(Object.values(map).flatMap(entry => entry.actions))];
  assert.deepEqual((await boxes()).sort(), [...offered, "profile"].sort());
  assert.equal(await page.locator("#action-groups input:not(:checked)").count(), 0);
  assert.deepEqual(await page.locator("#action-groups legend").allTextContents(), ["Images", "Video", "Documents"]);

  const chips = () => page.locator("#selected-ext-actions .action-chip").allTextContents();
  await page.locator('.ext-item[data-ext="jpg"]').click();
  assert.deepEqual(await chips(), ["compress", "resize", "resize-window", "fit-size", "strip", "combine", "extract-text", "custom"]);
  await page.locator("#action-strip").press("Space");
  assert.equal(await page.evaluate(() => document.activeElement.id), "action-strip");
  assert.deepEqual(await chips(), ["compress", "resize", "resize-window", "fit-size", "combine", "extract-text", "custom"]);
  // Taking a change back leaves nothing to save.
  await page.locator("#action-strip").check();
  assert.equal(await page.locator("#save-btn").isDisabled(), true);

  await page.locator("#action-profile").uncheck();
  await page.locator('.action-toggle:has(#action-merge-pdf)').click();
  await page.locator("#save-btn").click();
  await page.locator("#save-btn:disabled").waitFor();
  const saved = await page.evaluate(() => window.writes.at(-1));
  assert.deepEqual(saved.hidden_actions, ["profile", "merge-pdf"]);
  assert.deepEqual(saved.formats, {});
  assert.equal(await page.locator("#action-profile").isChecked(), false);

  // Other systems never list the profiles, but a saved choice stays.
  const linux = await open("linux", ["profile", "strip"]);
  assert.equal(await linux.locator("#action-profile").count(), 0);
  assert.equal(await linux.locator("#action-strip").isChecked(), false);
  await linux.locator("#action-strip").check();
  await linux.locator("#save-btn").click();
  await linux.locator("#save-btn:disabled").waitFor();
  assert.deepEqual(await linux.evaluate(() => window.writes.at(-1).hidden_actions), ["profile"]);
});

test("bottom bar hides on Operations and Tools when clean while keeping the live region", async t => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 900, height: 700 } });
  page.setDefaultTimeout(5000);
  await page.addInitScript(defaults => {
    window.__TAURI__ = { core: { invoke: async (command) => {
      if (command === "get_state") return { defaults, config: { language: "en", jpeg_quality: 90 }, platform: "windows" };
      if (command === "activity_list") return [{ id: "a", status: "completed", started: 1, total: 1, done: 1, entries: [] }];
      if (command === "dependency_status") return [];
      if (command === "update_state") return { current: "0.3.0", automatic: false };
      if (command === "report_details") return { version: "0.3.0", windows: "Windows 11" };
      if (command === "report_open") {
        if (window.failReport) throw new Error("blocked");
        return;
      }
      return [];
    } } };
  }, map);
  await page.goto(UI_URL);
  await page.locator('#view-operations:not([hidden])').waitFor();

  const liveRegionActive = () => page.evaluate(() => {
    let node = document.querySelector("#status-banner");
    if (!node || node.getAttribute("aria-live") !== "polite") return false;
    while (node && node !== document.documentElement) {
      const style = getComputedStyle(node);
      if (node.hidden || style.display === "none" || style.visibility === "hidden") return false;
      node = node.parentElement;
    }
    return true;
  });

  // Hidden on Operations when clean, but status live region remains mounted and unhidden for screen readers.
  assert.equal(await page.locator(".app-footer").isVisible(), false);
  assert.equal(await page.locator("#save-btn").isVisible(), false);
  assert.equal(await liveRegionActive(), true);

  // Hidden on Tools when clean, revealed when a status error appears, hidden again once cleared.
  await page.locator('a[href="#tools"]').click();
  await page.locator("#report-open:enabled").waitFor();
  assert.equal(await page.locator(".app-footer").isVisible(), false);
  assert.equal(await liveRegionActive(), true);

  await page.evaluate(() => { window.failReport = true; });
  await page.locator("#report-open").click();
  await page.locator('#status-banner[data-tone="error"]').waitFor();
  assert.equal(await page.locator(".app-footer").isVisible(), true);

  await page.evaluate(() => { window.failReport = false; });
  await page.locator("#report-open").click();
  await page.locator('#status-banner[data-tone="idle"]').waitFor({ state: "attached" });
  assert.equal(await page.locator(".app-footer").isVisible(), false);

  // Visible on Conversion, and remains visible on Tools and Operations when edits are unsaved.
  await page.locator('a[href="#conversion"]').click();
  assert.equal(await page.locator(".app-footer").isVisible(), true);
  await page.locator("#jpeg-quality").press("ArrowLeft");
  await page.locator('a[href="#tools"]').click();
  assert.equal(await page.locator(".app-footer").isVisible(), true);
  assert.equal(await page.locator("#save-btn").isVisible(), true);
  await page.locator('a[href="#activity"]').click();
  assert.equal(await page.locator(".app-footer").isVisible(), true);
});

test("keyboard focus returns after an update check and problem report action", async t => {
  const browser = await chromium.launch({ channel: process.env.FLIQ_BROWSER_CHANNEL });
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 900, height: 700 } });
  page.setDefaultTimeout(5000);
  await page.addInitScript(defaults => {
    window.__TAURI__ = { core: { invoke: async (command) => {
      await new Promise(resolve => setTimeout(resolve, 60));
      if (command === "get_state") return { defaults, config: { language: "en" }, platform: "windows" };
      if (command === "activity_list" || command === "dependency_status") return [];
      if (command === "update_state") return { current: "0.3.0", automatic: false, canInstall: false, due: false };
      if (command === "update_check") return null;
      if (command === "report_details") return { version: "0.3.0", windows: "Windows 11" };
      if (command === "report_open") {
        window.reportDone = true;
        return;
      }
      return [];
    } } };
  }, map);
  await page.goto(UI_URL);
  await page.locator('a[href="#tools"]').click();
  await page.locator("#update-check:enabled").waitFor();
  await page.locator("#update-check").focus();
  await page.keyboard.press("Enter");
  await page.locator('.updates-status[data-tone="success"]').waitFor();
  assert.equal(await page.evaluate(() => document.activeElement?.id), "update-check");

  await page.locator("#report-open:enabled").waitFor();
  await page.locator("#report-open").focus();
  await page.keyboard.press("Enter");
  await page.waitForFunction(() => window.reportDone);
  await page.locator("#report-open:enabled").waitFor();
  assert.equal(await page.evaluate(() => document.activeElement?.id), "report-open");
});
