// Run against an extracted Windows ZIP. Never register the menu on the host.
const { test } = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const { resolve, join } = require("node:path");
const { spawn, execFileSync } = require("node:child_process");
const { setTimeout: delay } = require("node:timers/promises");
const { chromium } = require("playwright");

const bin = resolve(process.env.FLIQ_WINDOWS_BIN || "target/release");
const fixtures = resolve(__dirname, "fixtures");

function profile(t) {
  const cwd = fs.mkdtempSync(join(os.tmpdir(), "fliQ şehir ışıkları "));
  const env = { ...process.env, APPDATA: cwd, LOCALAPPDATA: cwd, FLIQ_TEST_SESSION: require("node:crypto").randomUUID() };
  // A tool that this computer already has would count as installed.
  for (const key of Object.keys(env)) if (/^path$/i.test(key)) env[key] = join(process.env.SystemRoot, "System32");
  t.after(() => fs.promises.rm(cwd, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }));
  return { env, cwd, windowsHide: true };
}

// WebView2 may publish the file before releasing its write lock. Read the
// port inside the retry loop, only after the first line is complete.
function readDebugPort(candidates, read = fs.readFileSync) {
  for (const file of candidates) {
    try {
      const match = /^(\d{1,5})\r?\n/.exec(read(file, "utf8"));
      if (match && Number(match[1]) > 0 && Number(match[1]) <= 65535) {
        return Number(match[1]);
      }
    } catch (error) {
      if (error.code !== "ENOENT" && error.code !== "EBUSY") throw error;
    }
  }
  return null;
}

test("WebView2 port discovery tolerates startup locks and incomplete writes", () => {
  const candidates = ["profile", "fallback"];
  const fail = code => { throw Object.assign(new Error(code), { code }); };
  const reads = [() => fail("ENOENT"), () => fail("EBUSY"), () => "493", () => "49321\r\n/devtools/browser/id"];
  const read = file => file === "profile" ? reads.shift()() : fail("ENOENT");
  for (let i = 0; i < 3; i++) assert.equal(readDebugPort(candidates, read), null);
  assert.equal(readDebugPort(candidates, read), 49321);
  assert.equal(readDebugPort(candidates, file => file === "profile" ? "65536\n" : "9222\n"), 9222);
  assert.throws(() => readDebugPort(candidates, () => fail("EIO")), { code: "EIO" });
});

async function settings(options, check) {
  const folder = fs.mkdtempSync(join(options.cwd, "webview-"));
  const app = spawn(join(bin, "fliq-settings.exe"), [], {
    ...options, stdio: "ignore",
    env: { ...options.env, WEBVIEW2_USER_DATA_FOLDER: folder,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=0 --remote-debugging-address=127.0.0.1" },
  });
  let browser;
  try {
    const candidates = [join(folder, "EBWebView", "DevToolsActivePort"), join(folder, "DevToolsActivePort")];
    let port;
    for (let i = 0; i < 600; i++) {
      port = readDebugPort(candidates);
      if (port !== null) break;
      assert.equal(app.exitCode, null, "Settings exited during startup");
      await delay(100);
    }
    if (port === null) {
      // Inspect the isolated profile and this app's children before cleanup.
      let runtime = "unknown";
      try {
        runtime = execFileSync("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command",
          `@(Get-CimInstance Win32_Process -Filter "ParentProcessId=${app.pid} AND Name='msedgewebview2.exe'").Count`],
          { encoding: "utf8", timeout: 5000, windowsHide: true }).trim();
      } catch { /* Keep the original timeout if process inspection is unavailable. */ }
      const profileState = [folder, join(folder, "EBWebView")].map(dir => {
        try { return fs.readdirSync(dir).length; } catch { return "unavailable"; }
      });
      assert.fail("WebView2 did not expose its debugging port within 60 seconds. " +
        `Runtime children: ${runtime}, profile/EBWebView entry counts: ${profileState.join("/")}, ` +
        `port files present: ${candidates.map(file => fs.existsSync(file)).join("/")}`);
    }
    browser = await chromium.connectOverCDP("http://127.0.0.1:" + port, { timeout: 15000 });
    const context = browser.contexts()[0];
    const page = context.pages()[0] || await context.waitForEvent("page", { timeout: 15000 });
    page.setDefaultTimeout(10000);
    // Playwright forces a light page. Follow the window instead.
    await page.emulateMedia({ colorScheme: null });
    await page.locator('.nav-link[aria-current="page"]').waitFor();
    await check(page, app);
  } finally {
    try { await browser?.close(); } finally {
      if (app.exitCode === null && app.signalCode === null) {
        const stopped = require("node:events").once(app, "exit");
        app.kill();
        await stopped;
      }
    }
  }
}

// The title bar, which Windows also shows on the taskbar.
async function windowTitle(app, expected) {
  let title;
  for (let i = 0; i < 10 && title !== expected; i++) {
    if (i) await delay(200);
    title = Buffer.from(execFileSync("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command",
      `[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes((Get-Process -Id ${app.pid}).MainWindowTitle))`],
      { encoding: "utf8", timeout: 10000, windowsHide: true }), "base64").toString("utf8");
  }
  assert.equal(title, expected);
}

const view = (page, name) => page.locator('a[href="#' + name + '"]').click();

test("WebView2 rejects damaged PDFium without overwriting it and refreshes after recovery", async t => {
  const opts = profile(t);
  const { pdfium } = require("../assets/formats.json");
  const folder = join(opts.cwd, "fliQ", "pdfium", pdfium.sha256);
  fs.mkdirSync(folder, { recursive: true });
  const dll = join(folder, "pdfium.dll");
  fs.writeFileSync(dll, "damaged");
  await settings(opts, async page => {
    // A second start shows the open window and ends.
    execFileSync(join(bin, "fliq-settings.exe"), [], { ...opts, stdio: "ignore", timeout: 10000 });
    await view(page, "tools");
    await page.locator('#dep-pdfium[data-status="invalid"]').waitFor();
    assert.equal(await page.locator("#install-pdfium").isVisible(), false);
    assert.equal(await page.locator("#dep-pdfium code").textContent(), folder);
    await assert.rejects(page.evaluate(() => window.__TAURI__.core.invoke("install_dependency", { id: "pdfium" })), /SHA-256/);
    assert.equal(fs.readFileSync(dll, "utf8"), "damaged");
    fs.renameSync(folder, folder + "-backup");
    await page.locator("#dep-refresh").click();
    await page.locator('#dep-pdfium[data-status="missing"]').waitFor();
    assert.equal(await page.locator("#install-pdfium").isVisible(), true);
  });
});

// Undo uses the real Recycle Bin. Return the content it holds for this path
// and remove exactly that entry again.
function takeFromRecycleBin(path) {
  const root = join(path.slice(0, 3), "$Recycle.Bin");
  for (const user of fs.readdirSync(root)) {
    let names;
    try { names = fs.readdirSync(join(root, user)); } catch { continue; }
    for (const name of names.filter(name => name.startsWith("$I"))) {
      const record = join(root, user, name);
      let info;
      try { info = fs.readFileSync(record); } catch { continue; }
      if (!info.includes(Buffer.from(path + "\0", "utf16le"))) continue;
      const file = join(root, user, "$R" + name.slice(2));
      const bytes = fs.readFileSync(file);
      fs.rmSync(file);
      fs.rmSync(record);
      return bytes;
    }
  }
  return null;
}

test("WebView2 tracks Explorer results and only undoes unchanged outputs", async t => {
  const opts = profile(t);
  const input = join(opts.cwd, "örnek.webp");
  const second = join(opts.cwd, "ikinci.webp");
  const original = fs.readFileSync(join(fixtures, "sample.webp"));
  fs.writeFileSync(input, original);
  fs.writeFileSync(second, original);
  const skipped = join(opts.cwd, "same.png");
  fs.copyFileSync(join(fixtures, "sample.png"), skipped);
  fs.mkdirSync(join(opts.cwd, "fliQ"));
  fs.writeFileSync(join(opts.cwd, "fliQ", "config.toml"), 'notifications = false\nlanguage = "tr"\n');
  execFileSync(join(bin, "fliqw.exe"), ["convert", input, second, skipped, "--to", "png"], { ...opts, timeout: 30000 });
  const output = join(opts.cwd, "örnek.png");
  const bytes = fs.readFileSync(output);
  const edited = join(opts.cwd, "ikinci.png");
  fs.writeFileSync(edited, "user edit");
  await settings(opts, async page => {
    await page.locator('a[href="#activity"]').click();
    const batch = page.locator(".activity-batch");
    await batch.waitFor();
    assert.equal(await page.locator("#activity-title").textContent(), "İşlem merkezi");
    if (!(await batch.evaluate(el => el.open))) await batch.locator("summary").click();
    assert.equal(await batch.locator(".activity-undo").count(), 2);
    const entry = batch.locator(".activity-entry").filter({ hasText: "örnek.webp" });
    await entry.locator(".activity-undo").click();
    await entry.locator(".activity-cancel").click();
    assert.deepEqual(fs.readFileSync(output), bytes);
    await entry.locator(".activity-undo").click();
    await entry.locator(".activity-confirm").click();
    await entry.locator('.activity-badge[data-status="undone"]').waitFor();
    assert.equal(fs.existsSync(output), false);
    assert.equal(fs.existsSync(output + ".fliq-undo"), false);
    assert.deepEqual(takeFromRecycleBin(fs.realpathSync.native(opts.cwd) + "\\örnek.png"), bytes);
    const other = batch.locator(".activity-entry").filter({ hasText: "ikinci.webp" });
    await other.locator(".activity-undo").click();
    await other.locator(".activity-confirm").click();
    await page.locator(".activity-notice[data-tone=error]").waitFor();
    assert.equal(fs.readFileSync(edited, "utf8"), "user edit");
    await page.locator("#activity-clear").click();
    await page.locator(".activity-empty").waitFor();
    assert.deepEqual(fs.readFileSync(input), original);
    assert.deepEqual(fs.readFileSync(second), original);
    assert.deepEqual(fs.readFileSync(skipped), fs.readFileSync(join(fixtures, "sample.png")));
  });
});

test("WebView2 retries only the failed file after it is repaired", async t => {
  const opts = profile(t);
  const sample = fs.readFileSync(join(fixtures, "sample.webp"));
  const good = join(opts.cwd, "sağlam.webp");
  const broken = join(opts.cwd, "bozuk & boş.webp");
  fs.writeFileSync(good, sample);
  fs.writeFileSync(broken, "");
  fs.mkdirSync(join(opts.cwd, "fliQ"));
  fs.writeFileSync(join(opts.cwd, "fliQ", "config.toml"), 'notifications = false\nlanguage = "tr"\n');
  // The worker reports the failed file in its exit code.
  assert.throws(() => execFileSync(join(bin, "fliqw.exe"), ["convert", good, broken, "--to", "png"], { ...opts, timeout: 30000 }));
  fs.writeFileSync(broken, sample);
  await settings(opts, async page => {
    await page.locator('a[href="#activity"]').click();
    const batches = page.locator(".activity-batch");
    await batches.first().waitFor();
    if (!(await batches.first().evaluate(el => el.open))) await batches.first().locator("summary").click();
    assert.equal(await batches.first().locator(".activity-detail").filter({ hasText: "Dosya boş" }).count(), 1);
    await page.locator(".activity-retry").click();
    await page.locator('.activity-notice[data-tone="success"]').waitFor();
    await batches.nth(1).waitFor();
    await batches.first().locator('.activity-badge[data-status="completed"]').first().waitFor();
    assert.equal(await batches.first().locator(".activity-fraction").textContent(), "1/1");
    assert.equal(await page.locator(".activity-retry:visible").count(), 0);
    // A result that was moved away is reported instead of opening some folder.
    const output = join(opts.cwd, "bozuk & boş.png");
    fs.renameSync(output, output + ".moved");
    if (!(await batches.first().evaluate(el => el.open))) await batches.first().locator("summary").click();
    await batches.first().locator(".activity-output").click();
    await page.locator('.activity-notice[data-tone="error"]').waitFor();
    fs.renameSync(output + ".moved", output);
  });
  assert.ok(fs.existsSync(join(opts.cwd, "bozuk & boş.png")));
  assert.deepEqual(fs.readdirSync(opts.cwd).filter(name => name.startsWith("sağlam")).sort(), ["sağlam.png", "sağlam.webp"]);
  assert.deepEqual(fs.readFileSync(broken), sample);
});

test("WebView2 persists update consent separately and refuses installation from a portable build", async t => {
  const opts = profile(t);
  const prefs = join(opts.cwd, "fliQ", "updates.json");
  await settings(opts, async page => {
    await view(page, "tools");
    await page.locator("#update-auto:enabled").waitFor();
    assert.equal(await page.locator("#update-auto").isChecked(), false);
    await assert.rejects(page.evaluate(() => window.__TAURI__.core.invoke("update_check", {automatic: true})), /not due/);
    assert.equal(fs.existsSync(prefs), false);
    await view(page, "general");
    await page.locator('[data-lang="tr"]').click();
    await page.locator('html[lang="tr"]').waitFor();
    await view(page, "tools");
    await page.locator("#report-open:enabled").waitFor();
    assert.equal(await page.locator("#heading-report").textContent(), "Sorun bildir");
    const report = await page.locator("#report-details").textContent();
    assert.match(report, /^fliQ \d+\.\d+\.\d+\S* \(portable\) · Windows 1[01] .*\(build \d+(\.\d+)?\)$/);
    assert.ok(!report.includes(os.userInfo().username));
    assert.equal(await page.locator("#updates-title").textContent(), "Güncellemeler");
    await page.locator('label[for="update-auto"]').click();
    await page.locator("#update-auto:enabled").waitFor();
    assert.equal(JSON.parse(fs.readFileSync(prefs, "utf8")).automatic, true);
    await page.locator('label[for="update-auto"]').click();
    await page.locator("#update-auto:enabled").waitFor();
    assert.equal(JSON.parse(fs.readFileSync(prefs, "utf8")).automatic, false);
    await assert.rejects(page.evaluate(() => window.__TAURI__.core.invoke("update_install", {version: "999.0.0"})));
  });
});

test("WebView2 saves and reloads a Turkish draft without registering Explorer", async t => {
  const opts = profile(t);
  const config = join(opts.cwd, "fliQ", "config.toml");
  const row = (page, fmt) => page.locator('[data-target="' + fmt + '"]');
  await settings(opts, async (page, app) => {
    const original = fs.readFileSync(config, "utf8");
    // A test session starts in English, whatever Windows uses. Dark is the default.
    await windowTitle(app, "fliQ Settings");
    const dark = () => page.evaluate(() => matchMedia("(prefers-color-scheme: dark)").matches);
    assert.equal(await dark(), true);
    // The Save button is at the bottom, where a taskbar would cover it.
    assert.ok(await page.evaluate(() => screenY >= screen.availTop && screenY + outerHeight <= screen.availTop + screen.availHeight));
    await view(page, "general");
    await page.locator('[data-theme-choice="light"]').click();
    await page.waitForFunction(() => !matchMedia("(prefers-color-scheme: dark)").matches);
    await view(page, "tools");
    await page.locator('#dep-ffmpeg[data-status="missing"]').waitFor();
    await page.locator('#dep-pdfium[data-status="missing"]').waitFor();
    assert.equal(fs.existsSync(join(opts.cwd, "fliQ", "ffmpeg")), false);
    assert.equal(fs.existsSync(join(opts.cwd, "fliQ", "pdfium")), false);
    await view(page, "conversion");
    await page.locator("#profile-add").click();
    await page.locator('.profile-row [name="name"]').fill("Özel & Küçük");
    await page.locator('.profile-row [name="width"]').fill("321");
    await page.locator("#resize").fill("%50");
    await page.locator("#target-kb").fill("500");
    await page.locator("#video-quality").selectOption("high");
    await page.locator("#video-kb").fill("5000");
    await page.locator("#pdf-pages").fill("1, 3-5");
    await page.locator("#jpeg-quality").fill("89");
    assert.equal(await page.locator("#jpeg-quality-value").textContent(), "89");
    await view(page, "general");
    await page.locator('label[for="notifications"]').click();
    assert.equal(await page.locator("#notifications").isChecked(), false);
    await page.locator("#performance-mode").selectOption("performance");
    await page.locator("#advanced-details summary").click();
    await page.locator("#max-threads").fill("2");
    await view(page, "menu");
    await row(page, "gif").locator("input").uncheck();
    await row(page, "ico").locator(".drag-handle").dragTo(row(page, "png"), { targetPosition: { x: 33, y: 3 } });
    assert.equal(await page.locator(".target-row").first().getAttribute("data-target"), "ico");
    await view(page, "general");
    await page.locator('[data-lang="tr"]').click();
    await page.locator('html[lang="tr"]').waitFor();
    await view(page, "menu");
    assert.equal(await page.title(), "fliQ Ayarları");
    await windowTitle(app, "fliQ Ayarları");
    assert.equal(fs.readFileSync(config, "utf8"), original);
    assert.equal(await page.locator("#dep-title").textContent(), "İsteğe bağlı araçlar");
    assert.equal(await page.locator("#dep-ffmpeg .dep-status").textContent(), "Kurulu değil");
    assert.equal(await page.locator("#ext-search").getAttribute("aria-label"), "Uzantıları filtrele");
    assert.equal(await page.locator(".ext-group-label").first().textContent(), "Görseller");
    assert.equal(await page.locator(".action-chip").first().textContent(), "Sıkıştır");
    assert.equal(await page.locator('label[for="resize"]').textContent(), "Boyutlandır");
    assert.ok((await page.locator(".action-chip").allTextContents()).includes("Hedef boyuta sıkıştır"));
    assert.equal(await row(page, "ico").locator(".target-badge").innerText(), "ICO");
    assert.equal(await row(page, "gif").locator(".target-badge").innerText(), "GIF");
    await page.locator("#ext-search").fill("GİF");
    await page.locator('.ext-item[data-ext="gif"]').waitFor();
    await page.locator("#ext-search").fill("zzz");
    assert.equal(await page.locator("#ext-list .empty-state").textContent(), "Eşleşen uzantı yok");
    await page.locator("#ext-search").fill("");
    await page.locator("#reset-ext-btn").click();
    assert.equal(await row(page, "gif").locator("input").isChecked(), true);
    assert.equal(await page.locator(".target-row").first().getAttribute("data-target"), "png");
    await row(page, "gif").locator("input").uncheck();
    await row(page, "jpg").press("Alt+ArrowUp");
    await page.locator("#save-btn").click();
    await page.locator('[data-tone="success"]').waitFor({ state: "attached" });
    assert.match(fs.readFileSync(config, "utf8"), /jpeg_quality = 89/);
    assert.match(fs.readFileSync(config, "utf8"), /theme = "light"/);
  });
  await settings(opts, async (page, app) => {
    assert.equal(await page.title(), "fliQ Ayarları");
    await windowTitle(app, "fliQ Ayarları");
    assert.equal(await page.locator("#heading-profiles").textContent(), "Görsel profilleri");
    assert.equal(await page.locator('.profile-row [name="name"]').inputValue(), "Özel & Küçük");
    assert.equal(await page.locator('.profile-row [name="width"]').inputValue(), "321");
    assert.equal(await page.locator("#resize").inputValue(), "50%");
    assert.equal(await page.locator("#target-kb").inputValue(), "500 KB");
    assert.equal(await page.locator("#video-quality").inputValue(), "high");
    assert.equal(await page.locator("#video-kb").inputValue(), "5 MB");
    assert.equal(await page.locator("#pdf-pages").inputValue(), "1,3-5");
    assert.equal(await page.locator("#jpeg-quality").inputValue(), "89");
    assert.equal(await page.locator("#notifications").isChecked(), false);
    assert.equal(await page.locator("#performance-mode").inputValue(), "performance");
    assert.equal(await page.locator("#max-threads").inputValue(), "2");
    assert.equal(await row(page, "gif").locator("input").isChecked(), false);
    assert.equal(await page.locator(".target-row").first().getAttribute("data-target"), "jpg");
  });
  // Send the saved custom profile through the same batch path used by Explorer.
  const id = fs.readFileSync(config, "utf8").match(/id = "(custom-[a-z0-9]+)"/)[1];
  const source = join(opts.cwd, "düğün fotoğrafı.png");
  fs.copyFileSync(join(fixtures, "sample.png"), source);
  execFileSync(join(bin, "fliqw.exe"), ["shell-batch"], {
    ...opts, input: JSON.stringify(["profile", "--id", id, source]), timeout: 30000
  });
  checkImage(join(opts.cwd, "düğün fotoğrafı-Özel-Küçük.webp"), "webp");
});

const formats = {
  png: "89504e47", jpg: "ffd8ff", gif: "47494638", webp: "52494646",
  ico: "00000100", bmp: "424d", tiff: "49492a00"
};

function checkImage(file, format) {
  const data = fs.readFileSync(file);
  assert.ok(data.length > 16 && data.toString("hex").startsWith(formats[format]), file);
  if (format === "webp") assert.equal(data.toString("ascii", 8, 12), "WEBP");
}

test("portable CLI converts all 42 image pairs and keeps originals", t => {
  const opts = profile(t);
  const cli = (...args) => execFileSync(join(bin, "fliq.exe"), args, { ...opts, stdio: "pipe" });
  for (const from of Object.keys(formats)) {
    const input = join(opts.cwd, "kaynak-" + from + "." + from);
    const bytes = fs.readFileSync(join(fixtures, "sample." + from));
    fs.writeFileSync(input, bytes);
    for (const to of Object.keys(formats)) {
      cli("convert", input, "--to", to);
      if (to !== from) checkImage(join(opts.cwd, "kaynak-" + from + "." + to), to);
      else assert.ok(!fs.existsSync(join(opts.cwd, "kaynak-" + from + " (1)." + from)));
    }
    if (["png", "jpg", "webp"].includes(from)) {
      cli("strip", input);
      checkImage(join(opts.cwd, "kaynak-" + from + "-clean." + from), from);
      const message = cli("compress", input).toString();
      const compressed = join(opts.cwd, "kaynak-" + from + "-compressed." + from);
      if (fs.existsSync(compressed)) {
        assert.ok(fs.statSync(compressed).size <= bytes.length * 0.97);
        checkImage(compressed, from);
      } else assert.match(message, /already optimised/);
    }
    assert.deepEqual(fs.readFileSync(input), bytes);
  }
  const folder = join(opts.cwd, ...Array(5).fill("Çalışma Masası ".repeat(4).trim()));
  fs.mkdirSync(folder, { recursive: true });
  const input = join(folder, "ölçü.webp");
  assert.ok(input.length > 260);
  const bytes = fs.readFileSync(join(fixtures, "sample.webp"));
  fs.writeFileSync(input, bytes);
  fs.chmodSync(input, 0o444);
  try {
    fs.writeFileSync(join(folder, "ölçü.png"), "original");
    cli("convert", input, "--to", "png");
    checkImage(join(folder, "ölçü (1).png"), "png");
    assert.deepEqual(fs.readFileSync(input), bytes);
    assert.equal(fs.readFileSync(join(folder, "ölçü.png"), "utf8"), "original");
  } finally {
    fs.chmodSync(input, 0o600);
  }
});

test("portable background worker handles 50 Explorer-style requests once", async t => {
  const opts = profile(t);
  const dir = join(opts.cwd, "fliQ");
  fs.mkdirSync(dir);
  fs.writeFileSync(join(dir, "config.toml"), "notifications = false\nmax_threads = 2\n");
  const files = Array.from({length: 50}, (_, i) => join(opts.cwd, "görsel " + i));
  const bytes = fs.readFileSync(join(fixtures, "sample.webp"));
  const workers = [];
  const results = await Promise.all(files.map(stem => {
    const file = stem + ".webp";
    fs.writeFileSync(file, bytes);
    return new Promise(resolveExit => {
      const child = spawn(join(bin, "fliqw.exe"), ["convert", file, file, "--to", "png"],
        { ...opts, stdio: ["ignore", "pipe", "ignore"], timeout: 45000 });
      let output = "";
      child.stdout.setEncoding("utf8");
      child.stdout.on("data", chunk => { output += chunk; });
      child.on("error", resolveExit);
      child.on("close", code => {
        if (output.trim()) workers.push(output.trim());
        resolveExit(code);
      });
    });
  }));
  assert.deepEqual(results, files.map(() => 0));
  for (const stem of files) {
    checkImage(stem + ".png", "png");
    assert.deepEqual(fs.readFileSync(stem + ".webp"), bytes);
  }
  assert.equal(fs.readdirSync(opts.cwd).filter(f => f.endsWith(".png")).length, 50);
  assert.equal(workers.length, 1);
  assert.equal(workers[0].split(/\r?\n/).length, files.length);
});
