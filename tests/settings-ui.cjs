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
        case "update_state":
          return { current: "0.2.0", automatic: false, canInstall: false, due: false };
        case "get_state":
          return { defaults, config: saved, usage: { webp: { jpg: 5 } }, platform: "windows" };
        case "dependency_status":
          return [];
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
  assert.equal(await page.locator("#performance-mode").inputValue(), "balanced");
  await page.locator("#performance-mode").selectOption("eco");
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
  assert.equal(await page.locator("html").getAttribute("lang"), "tr");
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
  await page.locator('[data-lang="en"]').click();
  assert.equal(await page.locator("html").getAttribute("lang"), "en");
  await page.locator('[data-lang="tr"]').click();
  assert.equal(await page.locator("#platform-badge").innerText(), "WINDOWS");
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
  assert.equal(writes[0].performance_mode, "eco");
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
      if (command === "save_config") return { config: args.config };
      if (command === "activity_list") return window.cleared ? [] : [{ id: "b", status: "completed",
        started: 1, total: 1, done: 1, entries: [{ id: "0", name: "a.webp",
          status: window.undone ? "undone" : "completed", canUndo: !window.undone }] }];
      if (command === "activity_undo") { if (window.fail) throw "x"; window.undone = true; return; }
      if (command === "activity_clear") { window.cleared = true; return; }
      return [];
    } } };
  }, map);
  await page.goto(pathToFileURL(resolve(__dirname, "../fliq-settings/ui/index.html")).href);
  const has = selector => page.waitForFunction(s => document.activeElement?.matches(s), selector);
  const press = key => page.keyboard.press(key);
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
  await page.locator('[data-lang="tr"]').press("Enter");
  await page.locator('html[lang="tr"]').waitFor();
  await has('[data-lang="tr"]');
  assert.match(await rows.nth(1).locator(".move-up").getAttribute("aria-label"), /^Yukarı taşı: [A-Z]+ \(2\//);
  const name = page.locator('.profile-row [name="name"]');
  await name.fill("Kapak");
  assert.equal(await page.locator(".profile-row").getAttribute("aria-label"), "Kapak");
  await press("Control+s");
  await page.locator('#status-banner[data-tone="success"]').waitFor();
  await has('.profile-row [name="name"]');
  await page.locator("#save-btn").press("Enter");
  await page.locator('#status-banner[data-tone="success"]').waitFor();
  await has("#save-btn");
  await page.locator("#dep-refresh").press("Enter");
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
  for (const selector of ["#reregister-btn", '.ext-item[aria-selected="true"]', '[data-lang="tr"]']) {
    assert.equal(await page.locator(selector).evaluate(el => getComputedStyle(el).forcedColorAdjust), "none", selector);
  }
  await page.locator("#jpeg-quality").focus();
  await press("ArrowLeft");
  assert.equal(await page.locator("#jpeg-quality").evaluate(el => getComputedStyle(el).outlineStyle), "solid");
  await page.emulateMedia({ forcedColors: "none" });
  // The smallest window at 200% leaves 360 by 280 pixels.
  await page.setViewportSize({ width: 360, height: 280 });
  assert.ok(await page.evaluate(() => {
    const root = document.scrollingElement;
    return root.scrollWidth <= innerWidth && root.scrollHeight > innerHeight;
  }));
  await page.locator("#reregister-btn").scrollIntoViewIfNeeded();
  const box = await page.locator("#reregister-btn").boundingBox();
  assert.ok(box.x >= 0 && box.x + box.width <= 360 && box.y + box.height <= 280);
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
      window.calls.push([command, args]);
      if (command === "get_state") return { defaults, config: { jpeg_quality: 90 }, platform: "windows" };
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
  await page.goto(pathToFileURL(resolve(__dirname, "../fliq-settings/ui/index.html")).href);
  const install = page.locator("#install-ffmpeg");
  const notice = page.locator("#dependencies [role=status]");
  await install.waitFor();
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
  assert.deepEqual(await page.evaluate(() => window.calls.map(c => c[0])), ["get_state", "dependency_status", "report_details"]);
  await page.locator("#jpeg-quality").press("ArrowLeft");
  await page.locator("#dep-ffmpeg summary").click();
  assert.ok(await page.locator("#app-main").evaluate(el => el.scrollWidth <= el.clientWidth));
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
  await page.evaluate(() => { window.offline = true; });
  await page.locator("#dep-refresh").click();
  assert.match(await notice.textContent(), /Could not check/);
  await page.evaluate(() => { window.offline = false; });
  await page.locator("#dep-refresh").click();
  assert.equal(await page.locator("#dep-ffmpeg .dep-status").textContent(), "Verified");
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
        "ui-activity-retry": "Başarısızları yeniden dene", "ui-activity-retry-started": "Deneniyor.",
        "ui-activity-retry-failed": "Başlatılamadı.", "ui-activity-stills": "yalnız ilk kare", "ui-activity-still": "Animasyon korunmadı." };
      if (command === "activity_clear") { window.cleared = true; return; }
      if (command === "activity_retry") { if (window.offline) throw "x"; window.retried = args; return; }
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
        failed: 2, skipped: 0, stills: 1, retry: window.retried ? 0 : 2, entries: [
          { id: "0", name: "sample.webp", status: "completed", canUndo: true, detail: "sample.png", stills: 1 }
        ]
      }];
    } } };
  }, map);
  await page.goto(pathToFileURL(resolve(__dirname, "../fliq-settings/ui/index.html")).href);
  await page.locator('[data-lang="tr"]').click();
  await page.locator('a[href="#activity"]').click();
  await page.locator(".activity-batch").first().waitFor();
  assert.equal(await page.locator("#activity-title").textContent(), "İşlem merkezi");
  assert.equal(await page.locator("#activity img").count(), 0);
  const previous = page.locator(".activity-batch").last();
  // The count stays visible while the batch is closed.
  assert.equal(await previous.locator('.activity-count[data-tone="warning"]').innerText(), "1 yalnız ilk kare");
  await previous.locator("summary").click();
  assert.equal(await previous.locator(".activity-warning").innerText(), "Animasyon korunmadı.");
  const active = page.locator(".activity-batch").first();
  assert.ok(await active.locator('.activity-count[data-tone="warning"]').isHidden());
  assert.ok(await active.locator(".activity-warning").isHidden());
  // The reason follows the language. Records without translations keep their text.
  assert.equal(await active.locator(".activity-detail").first().innerText(), "Dosya kullanımda");
  assert.equal(await previous.locator(".activity-detail").first().innerText(), "sample.png");
  // Only a finished batch offers a retry, once, and focus stays in the batch.
  assert.ok(await active.locator(".activity-retry").isHidden());
  const retry = previous.locator(".activity-retry");
  assert.equal(await retry.innerText(), "Başarısızları yeniden dene (2)");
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
  assert.ok(await previous.locator(".activity-help").isHidden());
  const help = active.locator(".activity-help");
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
  await page.locator('a[href="#section-behavior"]').click();
  await page.waitForFunction(() => document.querySelector("#activity").getBoundingClientRect().top > innerHeight);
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
    await page.goto(pathToFileURL(resolve(__dirname, "../fliq-settings/ui/index.html")).href);
    await page.locator("#jpeg-quality").press("ArrowLeft");
    await page.locator('a[href="#updates"]').click();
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
    await page.goto(pathToFileURL(resolve(__dirname, "../fliq-settings/ui/index.html")).href);
    await page.locator(".target-row").first().waitFor();
    const calls = () => page.evaluate(() => window.calls.filter(([c]) => c.startsWith("report_")));
    const open = page.locator("#report-open");
    if (mode === "linux") {
      assert.equal(await page.locator("#report").isVisible(), false);
      assert.equal(await page.locator('a[href="#report"]').isVisible(), false);
      assert.deepEqual(await calls(), []);
    } else if (mode === "unavailable") {
      await page.locator("#report-details").filter({ hasText: "Could not open" }).waitFor();
      assert.ok(await open.isDisabled());
      await page.locator('[data-lang="tr"]').click();
      await page.locator("#report-details").filter({ hasText: "Form açılamadı" }).waitFor();
    } else {
      await page.locator('a[href="#report"]').click();
      await page.locator("#report-open:enabled").waitFor();
      const shown = "fliQ 1.0.0 (portable) · Windows 11 24H2 (build 26100.1)";
      assert.equal(await page.locator("#report-details").textContent(), shown);
      assert.equal((await calls()).length, 1);
      await page.evaluate(() => { window.offline = true; });
      await open.click();
      await page.locator('#status-banner[data-tone="error"]').waitFor();
      await page.evaluate(() => { window.offline = false; });
      await open.click();
      await page.locator('#status-banner[data-tone="idle"]').waitFor();
      assert.deepEqual((await calls()).map(([c]) => c), ["report_details", "report_open", "report_open"]);
      await page.locator('[data-lang="tr"]').click();
      await page.locator("#heading-report").filter({ hasText: "Sorun bildir" }).waitFor();
      assert.equal(await page.locator("#report-details").textContent(), shown);
      assert.ok(await page.locator("#app-main").evaluate(el => el.scrollWidth <= el.clientWidth));
    }
    await page.close();
  }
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
