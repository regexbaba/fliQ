(() => {
  "use strict";

  const FALLBACK_STRINGS = {
    "ui-images": "Images",
    "ui-video": "Video",
    "ui-audio": "Audio",
    "ui-documents": "Documents",
    "ui-other": "Other",
    "ui-no-matches": "No matching extensions",
    "ui-no-targets": "No conversion targets",
    "ui-customized": "Customized",
    "ui-sources": "Source extensions",
    "ui-filter": "Filter extensions",
    "ui-extensions": "Extensions",
    "ui-actions": "Built-in actions",
    "ui-targets": "Target formats",
    "ui-enable": "Enable",
    "ui-up": "Move up",
    "ui-down": "Move down",
    "ui-working": "Working…",
    "ui-title": "fliQ Settings",
    "ui-subtitle": "Your files stay on this computer.",
    "ui-section-quality": "Quality & size",
    "ui-jpeg-background": "JPEG background",
    "ui-jpeg-background-hint": "Fills transparent areas when saving as JPEG.",
    "ui-profile-limit": "Limit (KB)",
    "ui-profile-limit-error": "Enter a file size limit from 1 to 1000000 KB or leave it blank.",
    "ui-jpeg-quality": "JPEG quality",
    "ui-jpeg-quality-hint": "Used when converting other formats to JPEG.",
    "ui-webp-quality": "WebP quality",
    "ui-webp-lossless": "Lossless WebP",
    "ui-webp-lossless-hint": "Keeps exact pixels; the WebP quality slider then controls compression effort.",
    "ui-nav-operations": "Operations",
    "ui-nav-conversion": "Conversion",
    "ui-nav-menu": "Right-click menu",
    "ui-nav-tools": "Tools and updates",
    "ui-nav-general": "General",
    "ui-advanced": "Advanced",
    "ui-update-title": "Updates",
    "ui-update-current": "Current version",
    "ui-update-auto": "Check automatically",
    "ui-update-hint": "Check GitHub when Settings opens, at most once a day. This preference is saved immediately.",
    "ui-update-check": "Check now",
    "ui-update-checking": "Checking for updates…",
    "ui-update-latest": "You’re up to date.",
    "ui-update-available": "New version",
    "ui-update-install": "Update",
    "ui-update-confirm": "Download and run setup",
    "ui-update-cancel": "Cancel",
    "ui-update-installing": "Downloading and verifying the installer…",
    "ui-update-error": "Update failed. Check your connection or visit Releases.",
    "ui-update-manual": "Use Releases to update this installation manually.",
    "ui-update-launched": "Setup started. Save your edits and close Settings.",
    "ui-update-release": "Releases ↗",
    "ui-report-title": "Report a problem",
    "ui-report-hint": "Opens a public GitHub form with only the versions below filled in. File names, paths and logs are not included.",
    "ui-report-open": "Open GitHub form ↗",
    "ui-report-error": "Could not open the form. Visit github.com/regexbaba/fliQ/issues.",
    "ui-activity-title": "Operation center",
    "ui-activity-refresh": "Refresh",
    "ui-activity-empty": "Nothing here yet. Right-click a file in Explorer and choose fliQ. On Windows 11, fliQ may be under Show more options.",
    "ui-activity-running": "In progress",
    "ui-activity-completed": "Completed",
    "ui-activity-failed": "Failed",
    "ui-activity-failed-count": "failed",
    "ui-activity-skipped": "Skipped",
    "ui-activity-skipped-count": "skipped",
    "ui-activity-stills": "first frame only",
    "ui-activity-still": "Only the first frame of this animated file was kept.",
    "ui-activity-partials": "incomplete source",
    "ui-activity-partial": "The source file is incomplete, so part of the picture may be missing.",
    "ui-activity-help": "How to fix",
    "ui-activity-show": "Show in File Explorer",
    "ui-activity-missing": "This file is no longer there. It may have been moved, renamed or deleted.",
    "ui-activity-help-failed": "Could not open the page. Visit fliqconvert.vercel.app/en/errors in your browser.",
    "ui-activity-retry": "Retry unfinished files",
    "ui-activity-retry-started": "Retrying. The new operation appears at the top.",
    "ui-activity-retry-failed": "Could not start the retry. Refresh the list and try again.",
    "ui-activity-interrupted": "Interrupted",
    "ui-activity-cancelled": "Cancelled",
    "ui-activity-cancelled-count": "cancelled",
    "ui-activity-undo": "Undo",
    "ui-activity-undo-all": "Undo all listed",
    "ui-activity-confirm": "Move to Recycle Bin",
    "ui-activity-cancel": "Cancel",
    "ui-activity-undone": "Undone",
    "ui-activity-error": "Could not update operation history. Try again.",
    "ui-activity-changed": "Cannot undo. The created file was changed, moved or is in use.",
    "ui-activity-clear": "Clear history",
    "ui-activity-progress": "Progress",
    "ui-activity-hint": "Undo moves the created file to the Recycle Bin. Originals stay unchanged.",
    "ui-activity-truncated": "Showing { $shown } of { $done } processed files. All unfinished files are listed.",
    "ui-dep-tools": "Optional tools",
    "ui-dep-refresh": "Check again",
    "ui-dep-ffmpeg": "Video and audio conversion, video compression",
    "ui-dep-pdfium": "Convert PDF pages to images, merge, split and extract pages",
    "ui-dep-ready": "Verified",
    "ui-dep-missing": "Not installed",
    "ui-dep-invalid": "Verification failed",
    "ui-dep-repair": "Check folder permissions and move the damaged folder aside, then check again.",
    "ui-dep-location": "Installation folder",
    "ui-dep-install": "Install",
    "ui-dep-install-ffmpeg": "Install (~80 MB)",
    "ui-dep-install-pdfium": "Install (~4 MB)",
    "ui-dep-stage-download": "Downloading",
    "ui-dep-stage-verify": "Verifying",
    "ui-dep-stage-unpack": "Unpacking",
    "ui-dep-system": "Already on this computer",
    "ui-dep-checking": "Checking local files…",
    "ui-dep-installing": "Installing…",
    "ui-dep-cancelled": "Installation cancelled.",
    "ui-dep-failed": "Installation failed. Check your network connection and folder permissions, then try again.",
    "ui-dep-unavailable": "Could not check local files. Try again.",
    "ui-media-tools": "Video & PDF",
    "ui-video-quality": "Video quality",
    "ui-small": "Small file",
    "ui-balanced": "Balanced",
    "ui-high": "High quality",
    "ui-video-kb": "Video size limit",
    "ui-video-hint": "Used only by \"Fit video to size\": accepts KB or MB, e.g. 25 MB.",
    "ui-pdf-pages": "PDF pages to extract",
    "ui-pdf-hint": "Example: 1,3-5. Numbering starts at 1.",
    "ui-invalid-pages": "Enter page numbers or ascending ranges, e.g. 1,3-5.",
    "ui-invalid-video": "Enter a video size limit from 1 KB to 10000 MB.",
    "ui-profiles": "Image profiles",
    "ui-profile-hint": "Works on JPEG, HEIC and still PNG or WebP images. Saves a new copy without metadata.",
    "ui-profile-web": "Web · WebP · max width 1920 px · 80%",
    "ui-profile-email": "Email · JPEG · 1280 × 1280 · 75%",
    "ui-profile-social": "Social media · JPEG · 1080 × 1350 · 85%",
    "ui-profile-add": "Add profile",
    "ui-profile-name": "Profile name",
    "ui-profile-format": "Format",
    "ui-profile-width": "Max width (px)",
    "ui-profile-height": "Max height (px)",
    "ui-profile-quality": "Quality (%)",
    "ui-profile-remove": "Remove",
    "ui-profile-error": "Use unique profile names, dimensions from 1 to 65535 and quality from 1 to 100.",
    "ui-resize": "Resize",
    "ui-resize-hint": "Used only by \"Resize\": max width × height in pixels or 1–100%, never enlarges. HEIC photos are saved as JPEG.",
    "ui-target-kb": "Image size limit",
    "ui-target-hint": "Used only by \"Fit file size\": accepts KB or MB (e.g. 500 KB, 1.5 MB) and may reduce resolution. HEIC photos are saved as JPEG.",
    "ui-invalid-resize": "Enter 1–100% or dimensions up to 65535×65535 pixels (e.g. 1920x1080).",
    "ui-invalid-target-kb": "Enter an image size limit from 1 KB to 1000 MB.",
    "ui-compress-jpeg-quality": "Compress JPEG quality",
    "ui-compress-jpeg-quality-hint": "Used only by the \"Compress\" action on JPEG files.",
    "ui-performance-mode": "Resource usage",
    "ui-mode-eco": "Eco",
    "ui-mode-balanced": "Balanced",
    "ui-mode-performance": "Performance",
    "ui-mode-hint": "Controls how much of your computer fliQ uses at once. Performance tries GPU encoding first for video compression.",
    "ui-max-threads": "Max threads (0 = auto)",
    "ui-max-threads-hint": "0 lets the resource usage setting choose.",
    "ui-section-behavior": "General",
    "ui-notifications": "Desktop notifications",
    "ui-adaptive-ordering": "Put frequent formats first",
    "ui-adaptive-hint": "Moves your most used format to the top after 5 conversions on this computer.",
    "ui-clear-usage": "Reset usage history",
    "ui-clear-usage-hint": "Clears the local counts used for automatic ordering.",
    "ui-menu-repair": "Install or repair the menu",
    "ui-menu-repair-hint": "Saving updates the right-click menu automatically. On Windows 11, look under Show more options (Shift+F10) first. If fliQ is missing there too, use this.",
    "ui-language": "Language",
    "ui-theme": "Theme",
    "ui-theme-dark": "Dark",
    "ui-theme-light": "Light",
    "ui-theme-system": "System",
    "ui-language-hint": "Previews in this window immediately. Click Save to also update the right-click menu.",
    "ui-section-actions": "Actions in the menu",
    "ui-actions-hint": "Uncheck the ones you never use. They leave the menu of every file type.",
    "ui-section-formats": "Formats & order",
    "ui-formats-hint": "Choose an extension, pick which targets appear, and drag to reorder.",
    "ui-reset-extension": "Reset to default",
    "ui-uses-label": "uses",
    "ui-save": "Save",
    "ui-unsaved": "Unsaved changes",
    "ui-reregister": "Re-register menu",
    "ui-saved": "Settings saved.",
    "ui-saved-menu-updated": "Settings saved and right-click menu updated.",
    "ui-saved-menu-unchanged": "Settings saved. Right-click menu needed no changes.",
    "ui-saved-menu-none": "Settings saved. Right-click menu is not installed.",
    "ui-saved-menu-failed": "Settings saved, but the right-click menu could not be updated.",
    "ui-try-again": "Try again",
    "ui-reregistered": "Right-click menu updated",
    "ui-usage-cleared": "Local usage history cleared"
  };

  const EXTENSION_GROUPS = [
    { id: "images", exts: ["webp", "png", "jpg", "gif", "bmp", "tiff", "ico", "svg", "heic"] },
    { id: "video", exts: ["mp4", "mov", "mkv", "avi", "webm"] },
    { id: "audio", exts: ["wav", "flac", "m4a", "ogg", "mp3"] },
    { id: "documents", exts: ["md", "docx", "odt", "pptx", "xlsx", "pdf", "csv"] }
  ];

  const HASH_ROUTES = {
    activity: { view: "operations", targetId: "activity" },
    operations: { view: "operations", targetId: "activity" },
    "view-operations": { view: "operations", targetId: "activity" },
    conversion: { view: "conversion" },
    "view-conversion": { view: "conversion" },
    "section-quality": { view: "conversion", targetId: "section-quality" },
    "section-profiles": { view: "conversion", targetId: "section-profiles" },
    "section-media": { view: "conversion", targetId: "section-media" },
    menu: { view: "menu" },
    "view-menu": { view: "menu" },
    "section-actions": { view: "menu", targetId: "section-actions" },
    "section-formats": { view: "menu", targetId: "section-formats" },
    tools: { view: "tools" },
    "view-tools": { view: "tools" },
    dependencies: { view: "tools", targetId: "dependencies" },
    updates: { view: "tools", targetId: "updates" },
    report: { view: "tools", targetId: "report" },
    general: { view: "general" },
    "view-general": { view: "general" },
    "section-behavior": { view: "general", targetId: "section-behavior" }
  };

  const PERFORMANCE_MODES = new Set(["eco", "balanced", "performance"]);

  const THEMES = new Set(["dark", "light", "system"]);

  const state = {
    config: {
      jpeg_quality: 90,
      jpeg_background: "#ffffff",
      webp_quality: 85,
      webp_lossless: false,
      resize: "1920x1080",
      video_quality: "balanced",
      profiles: [],
      video_target_kb: 25000,
      pdf_pages: "1",
      target_kb: 1000,
      compress_jpeg_quality: 82,
      performance_mode: "balanced",
      max_threads: 0,
      notifications: true,
      language: "en",
      theme: "dark",
      adaptive_ordering: false,
      hidden_actions: [],
      formats: {}
    },
    draftTargetKb: "1 MB",
    draftVideoKb: "25 MB",
    savedSnapshot: "",
    activeView: "conversion",
    defaults: {},
    usage: {},
    strings: { ...FALLBACK_STRINGS },
    platform: "",
    selectedExt: null,
    searchQuery: "",
    rowOrder: {},
    busy: false,
    languageStyle: "short" // "short" ("en"/"tr") or "locale" ("en-US"/"tr-TR")
  };

  let dragTarget = null;
  function endDrag() {
    dragTarget = null;
    el.targetList.querySelector(".is-dragging")?.classList.remove("is-dragging");
    clearDropIndicators();
  }

  const el = {
    navLinks: [...document.querySelectorAll(".app-nav .nav-link")],
    views: [...document.querySelectorAll(".view")],
    jpegBackground: document.getElementById("jpeg-background"),
    jpegBackgroundReset: document.getElementById("jpeg-background-reset"),
    jpegBackgroundValue: document.getElementById("jpeg-background-value"),
    jpegQuality: document.getElementById("jpeg-quality"),
    jpegQualityValue: document.getElementById("jpeg-quality-value"),
    webpQuality: document.getElementById("webp-quality"),
    webpQualityValue: document.getElementById("webp-quality-value"),
    webpLossless: document.getElementById("webp-lossless"),
    resize: document.getElementById("resize"),
    videoQuality: document.getElementById("video-quality"),
    videoKb: document.getElementById("video-kb"),
    pdfPages: document.getElementById("pdf-pages"),
    targetKb: document.getElementById("target-kb"),
    compressJpegQuality: document.getElementById("compress-jpeg-quality"),
    compressJpegQualityValue: document.getElementById("compress-jpeg-quality-value"),
    performanceMode: document.getElementById("performance-mode"),
    maxThreads: document.getElementById("max-threads"),
    notifications: document.getElementById("notifications"),
    adaptiveOrdering: document.getElementById("adaptive-ordering"),
    clearUsageBtn: document.getElementById("clear-usage-btn"),
    themeGroup: document.getElementById("theme-group"),
    languageGroup: document.getElementById("language-group"),
    extSearch: document.getElementById("ext-search"),
    extList: document.getElementById("ext-list"),
    selectedExtBadge: document.getElementById("selected-ext-badge"),
    selectedExtActions: document.getElementById("selected-ext-actions"),
    resetExtBtn: document.getElementById("reset-ext-btn"),
    targetList: document.getElementById("target-list"),
    appFooter: document.querySelector(".app-footer"),
    footerActions: document.querySelector(".footer-actions"),
    statusBanner: document.getElementById("status-banner"),
    statusText: document.getElementById("status-text"),
    statusRetryBtn: document.getElementById("status-retry-btn"),
    unsavedIndicator: document.getElementById("unsaved-indicator"),
    saveBtn: document.getElementById("save-btn"),
    reregisterBtn: document.getElementById("reregister-btn")
  };

  function getInvoke() {
    if (window.__TAURI__ && window.__TAURI__.core && typeof window.__TAURI__.core.invoke === "function") {
      return window.__TAURI__.core.invoke;
    }
    if (window.__TAURI_INTERNALS__ && typeof window.__TAURI_INTERNALS__.invoke === "function") {
      return window.__TAURI_INTERNALS__.invoke;
    }
    return null;
  }

  async function callBackend(command, args) {
    const invoke = getInvoke();
    if (!invoke) {
      throw new Error("Tauri IPC bridge unavailable");
    }
    return args !== undefined ? invoke(command, args) : invoke(command);
  }

  function t(key) {
    return state.strings[key] || FALLBACK_STRINGS[key] || key;
  }

  function formatCountLabel(template, count) {
    if (/\{\s*\$?count\s*\}/i.test(template)) {
      return template.replace(/\{\s*\$?count\s*\}/gi, String(count));
    }
    return `${count} ${template}`;
  }

  function normalizeLangCode(lang) {
    if (!lang || typeof lang !== "string") return "en";
    const lower = lang.trim().toLowerCase();
    if (lower.startsWith("tr")) return "tr";
    return "en";
  }

  function toBackendLang(shortCode) {
    if (state.languageStyle === "locale") {
      return shortCode === "tr" ? "tr-TR" : "en-US";
    }
    return shortCode;
  }

  function formatSizeKb(kb, lang) {
    const n = Number(kb);
    if (!Number.isFinite(n) || n <= 0) return "";
    const rounded = Math.round(n);
    if (rounded >= 1000 && rounded % 10 === 0) {
      const mb = String(rounded / 1000);
      return `${lang === "tr" ? mb.replace(".", ",") : mb} MB`;
    }
    return `${rounded} KB`;
  }

  function parseSizeKb(raw) {
    if (typeof raw === "number") {
      return Number.isInteger(raw) && raw >= 1 ? raw : null;
    }
    const text = String(raw ?? "").trim();
    if (!text) return null;
    const match = /^(\d+(?:[.,]\d+)?)\s*(mb|kb)?$/i.exec(text);
    if (!match) return null;
    const numText = match[1];
    const unit = (match[2] || "kb").toLowerCase();
    if (unit === "mb") {
      const num = Number(numText.replace(",", "."));
      if (!Number.isFinite(num) || num * 1000 < 1) return null;
      return Math.round(num * 1000);
    }
    if (/[.,]/.test(numText)) return null;
    const num = Number(numText);
    return Number.isSafeInteger(num) && num >= 1 ? num : null;
  }

  function formatBytes(bytes, lang) {
    const n = Number(bytes);
    if (!Number.isFinite(n) || n < 0) return "";
    if (n >= 1000000) {
      const mb = (n / 1000000).toFixed(1).replace(/\.0$/, "");
      return `${lang === "tr" ? mb.replace(".", ",") : mb} MB`;
    }
    if (n >= 1000) return `${Math.round(n / 1000)} KB`;
    return `${Math.round(n)} B`;
  }

  function clampInt(val, min, max, fallback) {
    const parsed = Number.parseInt(String(val), 10);
    if (!Number.isFinite(parsed)) return fallback;
    return Math.min(max, Math.max(min, parsed));
  }

  function normalizePerformanceMode(mode) {
    return PERFORMANCE_MODES.has(mode) ? mode : "balanced";
  }

  function arraysEqual(a, b) {
    if (a.length !== b.length) return false;
    for (let i = 0; i < a.length; i += 1) {
      if (a[i] !== b[i]) return false;
    }
    return true;
  }

  function resolveHash(hash) {
    const raw = String(hash || "").replace(/^#/, "").trim();
    return raw ? (HASH_ROUTES[raw] || null) : null;
  }

  function isViewAvailable(viewName) {
    const link = el.navLinks.find((node) => node.dataset.view === viewName);
    return Boolean(link && !link.hidden);
  }

  function showView(viewName, { targetId = null, updateHash = false } = {}) {
    const resolved = isViewAvailable(viewName) ? viewName : "conversion";
    state.activeView = resolved;

    for (const view of el.views) {
      view.hidden = view.dataset.view !== resolved;
    }

    let activeHref = "";
    for (const link of el.navLinks) {
      const current = link.dataset.view === resolved;
      if (current) {
        link.setAttribute("aria-current", "page");
        activeHref = link.getAttribute("href") || "";
      } else {
        link.removeAttribute("aria-current");
      }
    }

    if (updateHash && activeHref && window.location.hash !== activeHref) {
      try {
        history.replaceState(null, "", activeHref);
      } catch {
        // Ignore restricted history APIs.
      }
    }

    document.getElementById("activity")?.dispatchEvent(new Event("activity-visibility"));
    if (resolved === "tools") document.getElementById("dependencies").dispatchEvent(new Event("dependencies-show"));
    updateFooterVisibility();

    const main = document.getElementById("app-main");
    if (targetId) {
      const target = document.getElementById(targetId);
      if (target && !target.hidden) {
        target.scrollIntoView({ block: "start" });
        return;
      }
    }
    if (main) main.scrollTop = 0;
  }

  function updateFooterVisibility() {
    if (!el.appFooter) return;
    const canHide = state.activeView === "operations" || state.activeView === "tools";
    const hide = canHide && !hasUnsavedChanges() && !el.statusText.textContent.trim() && el.statusRetryBtn.hidden;
    el.appFooter.classList.toggle("is-collapsed", hide);
    if (el.footerActions) el.footerActions.hidden = hide;
  }

  function setStatus(tone, message, { retryMenu = false } = {}) {
    el.statusBanner.dataset.tone = tone;
    el.statusText.textContent = message || "";
    el.statusRetryBtn.hidden = !retryMenu;
    updateFooterVisibility();
  }

  function configSnapshot() {
    const cleanFormats = {};
    const formats = state.config.formats || {};
    for (const ext of Object.keys(formats).sort()) {
      const defaults = getDefaultTargets(ext);
      const list = Array.isArray(formats[ext]) ? formats[ext] : [];
      if (!arraysEqual(list, defaults)) {
        cleanFormats[ext] = [...list];
      }
    }
    const targetKb = parseSizeKb(state.draftTargetKb);
    const videoKb = parseSizeKb(state.draftVideoKb);
    return JSON.stringify({
      jpeg_background: state.config.jpeg_background,
      jpeg_quality: Number(state.config.jpeg_quality),
      webp_quality: Number(state.config.webp_quality),
      webp_lossless: Boolean(state.config.webp_lossless),
      resize: String(state.config.resize ?? "").trim().replace(/\s*[X×]\s*/g, "x"),
      video_quality: String(state.config.video_quality ?? "balanced"),
      profiles: (state.config.profiles || []).map((p) => ({
        id: String(p.id ?? ""),
        name: String(p.name ?? ""),
        format: String(p.format ?? "webp"),
        width: String(p.width ?? ""),
        height: String(p.height ?? ""),
        limit_kb: String(p.limit_kb ?? ""),
        quality: p.format === "png" ? "100" : String(p.quality ?? "")
      })),
      video_target_kb: videoKb === null ? String(state.draftVideoKb ?? "").trim() : videoKb,
      pdf_pages: String(state.config.pdf_pages ?? "").trim(),
      target_kb: targetKb === null ? String(state.draftTargetKb ?? "").trim() : targetKb,
      compress_jpeg_quality: Number(state.config.compress_jpeg_quality),
      performance_mode: normalizePerformanceMode(state.config.performance_mode),
      max_threads: Number(state.config.max_threads),
      notifications: Boolean(state.config.notifications),
      language: normalizeLangCode(state.config.language),
      theme: state.config.theme,
      adaptive_ordering: Boolean(state.config.adaptive_ordering),
      hidden_actions: [...state.config.hidden_actions].sort(),
      formats: cleanFormats
    });
  }

  function hasUnsavedChanges() {
    return Boolean(state.savedSnapshot) && configSnapshot() !== state.savedSnapshot;
  }

  function updateDirtyUI() {
    const dirty = hasUnsavedChanges();
    el.saveBtn.disabled = state.busy || !dirty;
    el.unsavedIndicator.hidden = !dirty;
    updateFooterVisibility();
  }

  // Rebuilt lists replace their nodes, so focus is remembered as a selector.
  function focusedSelector() {
    const node = document.activeElement;
    if (!node || node === document.body) return "";
    if (node.id) return "#" + node.id;
    if (node.dataset.lang) return `[data-lang="${node.dataset.lang}"]`;
    if (node.dataset.view) return `.nav-link[data-view="${node.dataset.view}"]`;
    if (node.dataset.ext) return `.ext-item[data-ext="${node.dataset.ext}"]`;
    const row = node.closest(".target-row");
    if (row) {
      const control = ["target-check", "move-up", "move-down"].find((name) => node.classList.contains(name));
      return `.target-row[data-target="${row.dataset.target}"]${control ? " ." + control : ""}`;
    }
    const profile = node.closest(".profile-row");
    if (profile) {
      const place = [...profile.parentNode.children].indexOf(profile) + 1;
      return `.profile-row:nth-child(${place}) ${node.name ? `[name="${node.name}"]` : "button"}`;
    }
    return "";
  }

  function restoreFocus(selector) {
    if (!selector || document.activeElement !== document.body) return;
    let node = document.querySelector(selector);
    // At the end of the list one arrow is disabled, or Save became disabled after succeeding.
    if (node?.disabled) {
      node = node.parentElement?.querySelector("button:not(:disabled)")
        || (!el.statusRetryBtn.hidden ? el.statusRetryBtn : null)
        || document.querySelector('.nav-link[aria-current="page"]');
    }
    node?.focus();
  }

  let focusBeforeWork = "";
  function setBusy(isBusy) {
    if (isBusy) focusBeforeWork = focusedSelector();
    state.busy = isBusy;
    document.getElementById("app-main").inert = isBusy;
    el.saveBtn.disabled = isBusy || !hasUnsavedChanges();
    el.reregisterBtn.disabled = isBusy;
    el.statusRetryBtn.disabled = isBusy;
    el.clearUsageBtn.disabled = isBusy;
    const langBtns = el.languageGroup.querySelectorAll(".segmented-btn");
    langBtns.forEach((btn) => {
      btn.disabled = isBusy;
    });
    if (!isBusy) restoreFocus(focusBeforeWork);
  }

  function getDefaultTargets(ext) {
    const entry = state.defaults[ext];
    return entry && Array.isArray(entry.targets) ? entry.targets : [];
  }

  function getEnabledTargets(ext) {
    const defaults = getDefaultTargets(ext);
    const custom = state.config.formats && state.config.formats[ext];
    if (Array.isArray(custom)) {
      const valid = new Set(defaults);
      const seen = new Set();
      return custom.filter((fmt) => {
        if (!valid.has(fmt) || seen.has(fmt)) return false;
        seen.add(fmt);
        return true;
      });
    }
    return [...defaults];
  }

  function ensureRowOrder(ext) {
    const defaults = getDefaultTargets(ext);
    const enabled = getEnabledTargets(ext);
    const existing = state.rowOrder[ext];

    if (Array.isArray(existing) && existing.length === defaults.length && defaults.every((d) => existing.includes(d))) {
      return existing;
    }

    const enabledSet = new Set(enabled);
    const disabled = defaults.filter((fmt) => !enabledSet.has(fmt));
    state.rowOrder[ext] = [...enabled, ...disabled];
    return state.rowOrder[ext];
  }

  function syncFormatsEntry(ext, enabledSet) {
    const defaults = getDefaultTargets(ext);
    const order = ensureRowOrder(ext);
    const orderedEnabled = order.filter((fmt) => enabledSet.has(fmt));

    if (!state.config.formats || typeof state.config.formats !== "object") {
      state.config.formats = {};
    }

    if (arraysEqual(orderedEnabled, defaults)) {
      delete state.config.formats[ext];
    } else {
      state.config.formats[ext] = orderedEnabled;
    }
    updateDirtyUI();
  }

  function isCustomizedExt(ext) {
    return Boolean(
      state.config.formats &&
      Object.prototype.hasOwnProperty.call(state.config.formats, ext)
    );
  }

  function clearAllInvalidFields() {
    document.querySelectorAll('[aria-invalid="true"]').forEach((node) => {
      node.removeAttribute("aria-invalid");
    });
  }

  function validationError(message, view, field) {
    const err = new Error(message);
    err.view = view;
    err.field = field || null;
    return err;
  }

  function buildConfigPayload() {
    const cleanFormats = {};
    const formats = state.config.formats || {};
    for (const ext of Object.keys(formats)) {
      const defaults = getDefaultTargets(ext);
      const list = Array.isArray(formats[ext]) ? formats[ext] : [];
      if (!arraysEqual(list, defaults)) {
        cleanFormats[ext] = [...list];
      }
    }

    const size = String(state.config.resize ?? "")
      .trim()
      .replace(/^%\s*(\d+)$/, "$1%")
      .replace(/^(\d+)\s*%$/, "$1%")
      .replace(/\s*[xX×]\s*/, "x");
    const box = /^(\d{1,5})x(\d{1,5})$/.exec(size);
    const valid = box
      ? box.slice(1).every((n) => Number(n) > 0 && Number(n) <= 65535)
      : /^(?:[1-9]\d?|100)%$/.test(size);
    if (!valid) {
      throw validationError(t("ui-invalid-resize"), "conversion", el.resize);
    }
    const kb = parseSizeKb(state.draftTargetKb);
    if (kb === null || kb < 1 || kb > 1000000) {
      throw validationError(t("ui-invalid-target-kb"), "conversion", el.targetKb);
    }
    const names = new Set();
    const profileRows = document.querySelectorAll("#profile-list .profile-row");
    const profiles = state.config.profiles.map((p, index) => {
      const row = profileRows[index];
      const name = p.name.trim();
      const key = name.toLowerCase();
      const inRange = (n, max) => Number.isInteger(n) && n >= 1 && n <= max;
      const quality = p.format === "png" ? 100 : Number(p.quality);
      if (!name || names.has(key)) {
        throw validationError(t("ui-profile-error"), "conversion", row?.querySelector('[name="name"]'));
      }
      if (!inRange(Number(p.width), 65535)) {
        throw validationError(t("ui-profile-error"), "conversion", row?.querySelector('[name="width"]'));
      }
      if (!inRange(Number(p.height), 65535)) {
        throw validationError(t("ui-profile-error"), "conversion", row?.querySelector('[name="height"]'));
      }
      if (!inRange(quality, 100)) {
        throw validationError(t("ui-profile-error"), "conversion", row?.querySelector('[name="quality"]'));
      }
      const limit = p.limit_kb === "" || p.limit_kb == null ? undefined : Number(p.limit_kb);
      const field = row?.querySelector('[name="limit_kb"]');
      if (field?.validity.badInput || (limit !== undefined && !inRange(limit, 1000000))) {
        throw validationError(t("ui-profile-limit-error"), "conversion", field);
      }
      names.add(key);
      return { ...p, name, width: Number(p.width), height: Number(p.height), quality, limit_kb: limit };
    });
    const videoKb = parseSizeKb(state.draftVideoKb);
    if (videoKb === null || videoKb < 1 || videoKb > 10000000) {
      throw validationError(t("ui-invalid-video"), "conversion", el.videoKb);
    }
    const pages = state.config.pdf_pages.trim().replace(/\s*([,-])\s*/g, "$1");
    if (!pages.split(",").every((part) => {
      const range = /^([1-9]\d*)(?:-([1-9]\d*))?$/.exec(part);
      return range && Number(range[2] || range[1]) >= Number(range[1]) &&
        Number(range[2] || range[1]) <= 65535;
    })) {
      throw validationError(t("ui-invalid-pages"), "conversion", el.pdfPages);
    }
    return {
      jpeg_background: state.config.jpeg_background,
      jpeg_quality: clampInt(state.config.jpeg_quality, 1, 100, 90),
      webp_quality: clampInt(state.config.webp_quality, 0, 100, 85),
      webp_lossless: Boolean(state.config.webp_lossless),
      resize: size,
      video_quality: state.config.video_quality,
      profiles,
      video_target_kb: videoKb,
      pdf_pages: pages,
      target_kb: kb,
      compress_jpeg_quality: clampInt(state.config.compress_jpeg_quality, 1, 100, 82),
      performance_mode: normalizePerformanceMode(state.config.performance_mode),
      max_threads: clampInt(state.config.max_threads, 0, 64, 0),
      notifications: Boolean(state.config.notifications),
      language: state.config.language || "en",
      theme: state.config.theme,
      adaptive_ordering: Boolean(state.config.adaptive_ordering),
      hidden_actions: [...state.config.hidden_actions],
      formats: cleanFormats
    };
  }

  function applyTranslations() {
    document.title = t("ui-title");
    document.documentElement.lang = normalizeLangCode(state.config.language);

    document.querySelectorAll("[data-i18n-aria]").forEach((node) => {
      node.setAttribute("aria-label", t(node.dataset.i18nAria));
    });
    document.querySelectorAll("[data-i18n]").forEach((node) => {
      const key = node.getAttribute("data-i18n");
      if (key) {
        node.textContent = t(key);
      }
    });
  }

  function renderBackground() {
    el.jpegBackground.value = state.config.jpeg_background;
    el.jpegBackgroundValue.textContent = state.config.jpeg_background;
    el.jpegBackgroundReset.disabled = state.config.jpeg_background === "#ffffff";
  }

  function applyBackendState(payload, resetRowOrders = false) {
    if (!payload || typeof payload !== "object") return;

    if (payload.config && typeof payload.config === "object") {
      const incomingLang = payload.config.language;
      if (typeof incomingLang === "string" && incomingLang.includes("-")) {
        state.languageStyle = "locale";
      }
      state.config = {
        ...state.config,
        ...payload.config,
        jpeg_background: payload.config.jpeg_background?.toLowerCase() ?? "#ffffff",
        performance_mode: normalizePerformanceMode(payload.config.performance_mode ?? state.config.performance_mode),
        theme: THEMES.has(payload.config.theme) ? payload.config.theme : "dark",
        profiles: payload.config.profiles || [],
        hidden_actions: [...(payload.config.hidden_actions || [])],
        formats: payload.config.formats ? { ...payload.config.formats } : {}
      };
      const lang = normalizeLangCode(state.config.language);
      state.draftTargetKb = formatSizeKb(state.config.target_kb, lang);
      state.draftVideoKb = formatSizeKb(state.config.video_target_kb, lang);
    }

    if (payload.defaults && typeof payload.defaults === "object") {
      state.defaults = payload.defaults;
    }

    if (payload.usage && typeof payload.usage === "object") {
      state.usage = payload.usage;
    }

    if (payload.strings && typeof payload.strings === "object") {
      state.strings = { ...FALLBACK_STRINGS, ...payload.strings };
    }

    if (typeof payload.platform === "string") {
      state.platform = payload.platform;
    }

    if (resetRowOrders) {
      state.rowOrder = {};
    }

    const allExts = Object.keys(state.defaults);
    if (!state.selectedExt || !Object.prototype.hasOwnProperty.call(state.defaults, state.selectedExt)) {
      state.selectedExt = allExts.includes("webp") ? "webp" : (allExts[0] || null);
    }

    state.savedSnapshot = configSnapshot();
    renderAll();
  }

  function renderControls() {
    renderBackground();
    el.jpegQuality.value = String(state.config.jpeg_quality);
    el.jpegQualityValue.textContent = String(state.config.jpeg_quality);

    el.webpQuality.value = String(state.config.webp_quality);
    el.webpQualityValue.textContent = String(state.config.webp_quality);

    el.webpLossless.checked = Boolean(state.config.webp_lossless);

    el.resize.value = state.config.resize;
    el.videoQuality.value = state.config.video_quality;
    el.videoKb.value = state.draftVideoKb;
    el.pdfPages.value = state.config.pdf_pages;
    el.targetKb.value = state.draftTargetKb;
    el.compressJpegQuality.value = String(state.config.compress_jpeg_quality);
    el.compressJpegQualityValue.textContent = String(state.config.compress_jpeg_quality);

    el.performanceMode.value = normalizePerformanceMode(state.config.performance_mode);
    el.maxThreads.value = String(state.config.max_threads);
    el.notifications.checked = Boolean(state.config.notifications);
    el.adaptiveOrdering.checked = Boolean(state.config.adaptive_ordering);

    const activeLang = normalizeLangCode(state.config.language);
    el.languageGroup.querySelectorAll(".segmented-btn").forEach((btn) => {
      const isSelected = btn.dataset.lang === activeLang;
      btn.setAttribute("aria-pressed", String(isSelected));
    });
    el.themeGroup.querySelectorAll(".segmented-btn").forEach((btn) => {
      btn.setAttribute("aria-pressed", String(btn.dataset.themeChoice === state.config.theme));
    });

    updateDirtyUI();
  }

  function getGroupedExtensions() {
    const allExts = Object.keys(state.defaults);
    const query = state.searchQuery.trim().normalize("NFC").replace(/[İı]/g, "i").toLowerCase().replace(/^\./, "");

    const matches = (ext) => {
      if (!query) return true;
      if (ext.toLowerCase().includes(query)) return true;
      const targets = getDefaultTargets(ext);
      return targets.some((fmt) => fmt.toLowerCase().includes(query));
    };

    const assigned = new Set();
    const groups = [];

    for (const def of EXTENSION_GROUPS) {
      const items = def.exts.filter((ext) => Object.prototype.hasOwnProperty.call(state.defaults, ext) && matches(ext));
      items.forEach((ext) => assigned.add(ext));
      if (items.length > 0) {
        groups.push({ label: t("ui-" + def.id), exts: items });
      }
    }

    const others = allExts
      .filter((ext) => !assigned.has(ext) && matches(ext))
      .sort((a, b) => a.localeCompare(b));

    if (others.length > 0) {
      groups.push({ label: t("ui-other"), exts: others });
    }

    return groups;
  }

  function actionLabel(action) {
    if (action === "profile") return t("ui-profiles");
    return state.strings["ui-action-" + action] || action;
  }

  // The catalogue decides which actions exist and in what order.
  function renderActionGroups() {
    const container = document.getElementById("action-groups");
    const focused = focusedSelector();
    container.textContent = "";
    const listed = new Set();
    for (const group of EXTENSION_GROUPS) {
      const actions = [];
      const add = (action) => {
        if (listed.has(action)) return;
        listed.add(action);
        actions.push(action);
      };
      const offered = group.exts.flatMap((ext) => state.defaults[ext]?.actions || []);
      offered.forEach(add);
      // Only Explorer lists the image profiles.
      if (offered.includes("resize") && state.platform === "windows") add("profile");
      if (!actions.length) continue;

      const set = document.createElement("fieldset");
      set.className = "action-group";
      const legend = document.createElement("legend");
      legend.textContent = t("ui-" + group.id);
      set.appendChild(legend);
      for (const action of actions) {
        const label = document.createElement("label");
        label.className = "action-toggle";
        const box = document.createElement("input");
        box.type = "checkbox";
        box.className = "target-check";
        box.id = "action-" + action;
        box.checked = !state.config.hidden_actions.includes(action);
        box.addEventListener("change", () => {
          const hidden = state.config.hidden_actions.filter((name) => name !== action);
          state.config.hidden_actions = box.checked ? hidden : [...hidden, action];
          renderTargetList();
          updateDirtyUI();
        });
        const text = document.createElement("span");
        text.textContent = actionLabel(action);
        label.append(box, text);
        set.appendChild(label);
      }
      container.appendChild(set);
    }
    restoreFocus(focused);
  }

  function renderExtensionList() {
    const groups = getGroupedExtensions();
    const focused = focusedSelector();
    el.extList.innerHTML = "";

    if (groups.length === 0) {
      const empty = document.createElement("div");
      empty.className = "empty-state";
      empty.textContent = t("ui-no-matches");
      el.extList.appendChild(empty);
      return;
    }

    // One Tab stop for the whole list. The arrow keys move inside it.
    const listed = groups.some((group) => group.exts.includes(state.selectedExt));
    const tabStop = listed ? state.selectedExt : groups[0].exts[0];
    for (const group of groups) {
      const section = document.createElement("div");
      section.className = "ext-group";
      section.setAttribute("role", "group");
      section.setAttribute("aria-label", group.label);
      const heading = document.createElement("div");
      heading.className = "ext-group-label";
      heading.setAttribute("aria-hidden", "true");
      heading.textContent = group.label;
      section.appendChild(heading);
      el.extList.appendChild(section);

      for (const ext of group.exts) {
        const defaults = getDefaultTargets(ext);
        const enabled = getEnabledTargets(ext);

        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "ext-item";
        btn.setAttribute("role", "option");
        btn.setAttribute("aria-selected", String(ext === state.selectedExt));
        btn.dataset.ext = ext;
        btn.tabIndex = ext === tabStop ? 0 : -1;

        const left = document.createElement("span");
        left.className = "ext-item-left";

        const name = document.createElement("span");
        name.className = "ext-name";
        name.textContent = `.${ext}`;
        left.appendChild(name);

        if (isCustomizedExt(ext)) {
          const dot = document.createElement("span");
          dot.className = "custom-dot";
          dot.title = t("ui-customized");
          left.appendChild(dot);
        }

        const count = document.createElement("span");
        count.className = "ext-count";
        count.textContent = `${enabled.length}/${defaults.length}`;

        btn.appendChild(left);
        btn.appendChild(count);

        btn.addEventListener("click", () => {
          state.selectedExt = ext;
          renderExtensionList();
          renderTargetList();
        });

        section.appendChild(btn);
      }
    }
    restoreFocus(focused);
  }

  function clearDropIndicators() {
    el.targetList.querySelectorAll(".drop-before, .drop-after").forEach((node) => {
      node.classList.remove("drop-before", "drop-after");
    });
  }

  function moveTargetInOrder(ext, fromIndex, toIndex) {
    const order = ensureRowOrder(ext);
    if (fromIndex < 0 || fromIndex >= order.length || toIndex < 0 || toIndex >= order.length || fromIndex === toIndex) {
      return;
    }

    const enabledSet = new Set(getEnabledTargets(ext));
    const [moved] = order.splice(fromIndex, 1);
    order.splice(toIndex, 0, moved);
    state.rowOrder[ext] = order;

    syncFormatsEntry(ext, enabledSet);
    renderExtensionList();
    renderTargetList();
  }

  function renderTargetList() {
    endDrag();
    const ext = state.selectedExt;
    const focused = focusedSelector();
    el.targetList.innerHTML = "";
    el.selectedExtActions.innerHTML = "";

    if (!ext || !state.defaults[ext]) {
      el.selectedExtBadge.textContent = "—";
      el.resetExtBtn.disabled = true;
      return;
    }

    const entry = state.defaults[ext];
    const order = ensureRowOrder(ext);
    const enabledSet = new Set(getEnabledTargets(ext));
    const extUsage = (state.usage && state.usage[ext]) || {};

    el.selectedExtBadge.textContent = "." + ext.toUpperCase();
    el.resetExtBtn.disabled = !isCustomizedExt(ext) && arraysEqual(order, getDefaultTargets(ext));

    if (Array.isArray(entry.actions)) {
      for (const action of entry.actions) {
        if (state.config.hidden_actions.includes(action)) continue;
        const chip = document.createElement("span");
        chip.className = "action-chip";
        chip.textContent = actionLabel(action);
        el.selectedExtActions.appendChild(chip);
      }
    }

    if (order.length === 0) {
      const empty = document.createElement("li");
      empty.className = "empty-state";
      empty.textContent = t("ui-no-targets");
      el.targetList.appendChild(empty);
      return;
    }

    order.forEach((target, index) => {
      const isEnabled = enabledSet.has(target);
      const count = Number(extUsage[target] || 0);

      const li = document.createElement("li");
      li.className = `target-row${isEnabled ? "" : " is-disabled"}`;
      li.dataset.target = target;
      li.tabIndex = 0;
      const place = `${target.toUpperCase()} (${index + 1}/${order.length})`;
      li.setAttribute("aria-label", place);
      li.setAttribute("aria-keyshortcuts", "Alt+ArrowUp Alt+ArrowDown");

      // Drag grip icon
      const grip = document.createElement("span");
      grip.className = "drag-handle";
      grip.draggable = true;
      grip.setAttribute("aria-hidden", "true");
      grip.innerHTML = `<svg viewBox="0 0 12 16" width="12" height="16" fill="currentColor"><circle cx="3.5" cy="3.5" r="1.2"/><circle cx="8.5" cy="3.5" r="1.2"/><circle cx="3.5" cy="8" r="1.2"/><circle cx="8.5" cy="8" r="1.2"/><circle cx="3.5" cy="12.5" r="1.2"/><circle cx="8.5" cy="12.5" r="1.2"/></svg>`;

      // Enable/disable checkbox
      const checkbox = document.createElement("input");
      checkbox.type = "checkbox";
      checkbox.className = "target-check";
      checkbox.checked = isEnabled;
      checkbox.setAttribute("aria-label", `${t("ui-enable")}: ${target.toUpperCase()} (.${ext})`);
      checkbox.addEventListener("change", () => {
        const nextEnabled = new Set(getEnabledTargets(ext));
        if (checkbox.checked) {
          nextEnabled.add(target);
        } else {
          nextEnabled.delete(target);
        }
        syncFormatsEntry(ext, nextEnabled);
        renderExtensionList();
        renderTargetList();
      });

      // Target format label
      const badge = document.createElement("span");
      badge.className = "target-badge";
      badge.textContent = target.toUpperCase();

      // Local usage count
      const usageBadge = document.createElement("span");
      usageBadge.className = `target-usage${count > 0 ? " has-uses" : ""}`;
      usageBadge.textContent = formatCountLabel(t("ui-uses-label"), count);

      // Accessible up/down buttons
      const moves = document.createElement("div");
      moves.className = "row-moves";

      const upBtn = document.createElement("button");
      upBtn.type = "button";
      upBtn.className = "move-btn move-up";
      upBtn.textContent = "↑";
      upBtn.disabled = index === 0;
      upBtn.setAttribute("aria-label", `${t("ui-up")}: ${place}`);
      upBtn.addEventListener("click", (event) => {
        event.stopPropagation();
        moveTargetInOrder(ext, index, index - 1);
      });

      const downBtn = document.createElement("button");
      downBtn.type = "button";
      downBtn.className = "move-btn move-down";
      downBtn.textContent = "↓";
      downBtn.disabled = index === order.length - 1;
      downBtn.setAttribute("aria-label", `${t("ui-down")}: ${place}`);
      downBtn.addEventListener("click", (event) => {
        event.stopPropagation();
        moveTargetInOrder(ext, index, index + 1);
      });

      moves.appendChild(upBtn);
      moves.appendChild(downBtn);

      li.appendChild(grip);
      li.appendChild(checkbox);
      li.appendChild(badge);
      li.appendChild(usageBadge);
      li.appendChild(moves);

      // Keyboard reordering with Alt+ArrowUp / Alt+ArrowDown
      li.addEventListener("keydown", (event) => {
        if (event.altKey && event.key === "ArrowUp" && index > 0) {
          event.preventDefault();
          moveTargetInOrder(ext, index, index - 1);
        } else if (event.altKey && event.key === "ArrowDown" && index < order.length - 1) {
          event.preventDefault();
          moveTargetInOrder(ext, index, index + 1);
        }
      });

      // HTML5 Drag-and-Drop
      grip.addEventListener("dragstart", (event) => {
        dragTarget = target;
        li.classList.add("is-dragging");
        event.dataTransfer.effectAllowed = "move";
        event.dataTransfer.setData("text/plain", target);
      });

      const beforeMidpoint = (event) => {
        const rect = li.getBoundingClientRect();
        return event.clientY < rect.top + rect.height / 2;
      };

      li.addEventListener("dragover", (event) => {
        if (!dragTarget) return;
        event.preventDefault();
        clearDropIndicators();
        if (dragTarget === target) return;
        event.dataTransfer.dropEffect = "move";
        li.classList.add(beforeMidpoint(event) ? "drop-before" : "drop-after");
      });

      li.addEventListener("dragleave", (event) => {
        if (!li.contains(event.relatedTarget)) {
          li.classList.remove("drop-before", "drop-after");
        }
      });

      li.addEventListener("drop", (event) => {
        event.preventDefault();
        const source = dragTarget;
        // Reordering replaces the source DOM node, which can suppress dragend.
        endDrag();
        if (!source || source === target) return;
        const from = order.indexOf(source);
        if (from < 0) return;
        const insertion = beforeMidpoint(event) ? index : index + 1;
        moveTargetInOrder(ext, from, insertion > from ? insertion - 1 : insertion);
      });

      grip.addEventListener("dragend", endDrag);
      el.targetList.appendChild(li);
    });
    restoreFocus(focused);
  }

  function renderProfiles() {
    const list = document.getElementById("profile-list");
    const profiles = state.config.profiles;
    list.replaceChildren();
    document.getElementById("profile-add").disabled = profiles.length >= 4;
    profiles.forEach((profile, index) => {
      const row = document.getElementById("profile-template").content.firstElementChild.cloneNode(true);
      const quality = row.querySelector('[name="quality"]');
      quality.disabled = profile.format === "png";
      row.querySelectorAll("[data-i18n]").forEach((node) => { node.textContent = t(node.dataset.i18n); });
      row.querySelectorAll("input, select").forEach((field) => {
        field.value = profile[field.name] ?? "";
        field.addEventListener("input", () => {
          profile[field.name] = field.value;
          quality.disabled = profile.format === "png";
          nameRow();
          updateDirtyUI();
        });
      });
      const nameRow = () => {
        const name = profile.name.trim() || `${t("ui-profiles")} ${index + 1}`;
        row.setAttribute("aria-label", name);
        row.querySelector("button").setAttribute("aria-label", `${t("ui-profile-remove")}: ${name}`);
      };
      nameRow();
      row.querySelector("button").addEventListener("click", () => {
        profiles.splice(index, 1);
        renderProfiles();
        updateDirtyUI();
        document.getElementById("profile-add").focus();
      });
      list.append(row);
    });
  }

  function renderAll() {
    renderProfiles();
    applyTranslations();
    document.getElementById("dependencies").dispatchEvent(new Event("dependencies-language"));
    document.getElementById("updates").dispatchEvent(new Event("updates-language"));
    document.getElementById("activity").dispatchEvent(new Event("activity-language"));
    renderControls();
    renderActionGroups();
    renderExtensionList();
    renderTargetList();
  }

  async function saveSettings() {
    if (state.busy || !hasUnsavedChanges()) return;
    clearAllInvalidFields();
    let payload;
    try {
      payload = buildConfigPayload();
    } catch (err) {
      setStatus("error", err && err.message ? err.message : String(err));
      if (err && err.view) {
        showView(err.view, { updateHash: true });
      }
      if (err && err.field) {
        err.field.setAttribute("aria-invalid", "true");
        err.field.focus();
      }
      return;
    }
    setBusy(true);
    setStatus("working", t("ui-working"));
    try {
      const updated = await callBackend("save_config", { config: payload });
      applyBackendState(updated, false);
      const menu = updated && typeof updated.menu === "string" ? updated.menu : "";
      if (menu === "updated") {
        setStatus("success", t("ui-saved-menu-updated"));
      } else if (menu === "unchanged") {
        setStatus("success", t("ui-saved-menu-unchanged"));
      } else if (menu === "none") {
        setStatus("success", t("ui-saved-menu-none"));
      } else if (menu === "failed") {
        setStatus("error", t("ui-saved-menu-failed"), { retryMenu: true });
      } else {
        setStatus("success", t("ui-saved"));
      }
    } catch (err) {
      setStatus("error", err && err.message ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function reregisterMenu(fromRetry = false) {
    if (state.busy) return;
    setBusy(true);
    setStatus("working", t("ui-working"));
    try {
      const result = await callBackend("reregister_menu");
      let msg;
      if (result && typeof result.message === "string" && result.message.trim()) {
        msg = result.message;
      } else {
        const template = t("ui-reregistered");
        const count = result && typeof result.registered === "number" ? result.registered : 0;
        msg = /\{\s*\$?count\s*\}/i.test(template)
          ? template.replace(/\{\s*\$?count\s*\}/gi, String(count))
          : template;
      }
      setStatus("success", msg);
    } catch (err) {
      setStatus("error", err && err.message ? err.message : String(err), { retryMenu: fromRetry });
    } finally {
      setBusy(false);
    }
  }

  async function clearUsageHistory() {
    if (state.busy) return;
    setBusy(true);
    setStatus("working", t("ui-working"));
    try {
      await callBackend("clear_usage");
      state.usage = {};
      renderTargetList();
      setStatus("success", t("ui-usage-cleared"));
    } catch (err) {
      setStatus("error", err && err.message ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  function bindEvents() {
    for (const link of el.navLinks) {
      link.addEventListener("click", (event) => {
        event.preventDefault();
        showView(link.dataset.view, { updateHash: true });
      });
    }

    window.addEventListener("hashchange", () => {
      const route = resolveHash(window.location.hash);
      if (route) showView(route.view, { targetId: route.targetId, updateHash: false });
    });

    window.addEventListener("beforeunload", (event) => {
      if (hasUnsavedChanges()) {
        event.preventDefault();
        event.returnValue = "";
      }
    });

    document.getElementById("app-main").addEventListener("input", (event) => {
      event.target?.removeAttribute?.("aria-invalid");
    });

    document.getElementById("profile-add").addEventListener("click", () => {
      const id = "custom-" + Array.from(crypto.getRandomValues(new Uint8Array(6)),
        (n) => n.toString(16).padStart(2, "0")).join("");
      state.config.profiles.push({ id, name: "", format: "webp", width: 1920, height: 1080, quality: 80 });
      renderProfiles();
      updateDirtyUI();
      document.querySelector("#profile-list > :last-child input").focus();
    });
    // Native HTML dragging is enabled, but external drops must never navigate away.
    document.addEventListener("dragover", (event) => event.preventDefault());
    document.addEventListener("drop", (event) => {
      event.preventDefault();
      endDrag();
    });

    el.jpegBackgroundReset.addEventListener("click", () => {
      state.config.jpeg_background = "#ffffff";
      renderBackground();
      updateDirtyUI();
    });

    el.jpegBackground.addEventListener("input", () => {
      state.config.jpeg_background = el.jpegBackground.value;
      renderBackground();
      updateDirtyUI();
    });

    el.jpegQuality.addEventListener("input", () => {
      const value = clampInt(el.jpegQuality.value, 1, 100, 90);
      state.config.jpeg_quality = value;
      el.jpegQualityValue.textContent = String(value);
      updateDirtyUI();
    });

    el.webpQuality.addEventListener("input", () => {
      const value = clampInt(el.webpQuality.value, 0, 100, 85);
      state.config.webp_quality = value;
      el.webpQualityValue.textContent = String(value);
      updateDirtyUI();
    });

    el.webpLossless.addEventListener("change", () => {
      state.config.webp_lossless = el.webpLossless.checked;
      updateDirtyUI();
    });

    el.compressJpegQuality.addEventListener("input", () => {
      const value = clampInt(el.compressJpegQuality.value, 1, 100, 82);
      state.config.compress_jpeg_quality = value;
      el.compressJpegQualityValue.textContent = String(value);
      updateDirtyUI();
    });

    el.resize.addEventListener("input", () => {
      state.config.resize = el.resize.value;
      updateDirtyUI();
    });

    el.videoQuality.addEventListener("change", () => {
      state.config.video_quality = el.videoQuality.value;
      updateDirtyUI();
    });

    el.videoKb.addEventListener("input", () => {
      state.draftVideoKb = el.videoKb.value;
      const parsed = parseSizeKb(state.draftVideoKb);
      if (parsed !== null) state.config.video_target_kb = parsed;
      updateDirtyUI();
    });

    el.videoKb.addEventListener("change", () => {
      const parsed = parseSizeKb(el.videoKb.value);
      if (parsed !== null && parsed >= 1 && parsed <= 10000000) {
        state.config.video_target_kb = parsed;
        state.draftVideoKb = formatSizeKb(parsed, normalizeLangCode(state.config.language));
        el.videoKb.value = state.draftVideoKb;
      }
      updateDirtyUI();
    });

    el.pdfPages.addEventListener("input", () => {
      state.config.pdf_pages = el.pdfPages.value;
      updateDirtyUI();
    });

    el.targetKb.addEventListener("input", () => {
      state.draftTargetKb = el.targetKb.value;
      const parsed = parseSizeKb(state.draftTargetKb);
      if (parsed !== null) state.config.target_kb = parsed;
      updateDirtyUI();
    });

    el.targetKb.addEventListener("change", () => {
      const parsed = parseSizeKb(el.targetKb.value);
      if (parsed !== null && parsed >= 1 && parsed <= 1000000) {
        state.config.target_kb = parsed;
        state.draftTargetKb = formatSizeKb(parsed, normalizeLangCode(state.config.language));
        el.targetKb.value = state.draftTargetKb;
      }
      updateDirtyUI();
    });

    el.performanceMode.addEventListener("change", () => {
      state.config.performance_mode = normalizePerformanceMode(el.performanceMode.value);
      updateDirtyUI();
    });

    el.maxThreads.addEventListener("input", () => {
      if (el.maxThreads.value.trim() === "") return;
      state.config.max_threads = clampInt(el.maxThreads.value, 0, 64, state.config.max_threads);
      updateDirtyUI();
    });

    el.maxThreads.addEventListener("change", () => {
      const value = clampInt(el.maxThreads.value, 0, 64, 0);
      state.config.max_threads = value;
      el.maxThreads.value = String(value);
      updateDirtyUI();
    });

    el.notifications.addEventListener("change", () => {
      state.config.notifications = el.notifications.checked;
      updateDirtyUI();
    });

    el.adaptiveOrdering.addEventListener("change", () => {
      state.config.adaptive_ordering = el.adaptiveOrdering.checked;
      updateDirtyUI();
    });

    el.languageGroup.querySelectorAll(".segmented-btn").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const chosen = btn.dataset.lang;
        if (!chosen || state.busy) return;
        if (normalizeLangCode(state.config.language) === chosen) return;
        const language = toBackendLang(chosen);
        setBusy(true);
        try {
          const strings = await callBackend("preview_language", { language });
          state.config.language = language;
          state.strings = { ...FALLBACK_STRINGS, ...strings };
          const parsedTarget = parseSizeKb(state.draftTargetKb);
          if (parsedTarget !== null) state.draftTargetKb = formatSizeKb(parsedTarget, chosen);
          const parsedVideo = parseSizeKb(state.draftVideoKb);
          if (parsedVideo !== null) state.draftVideoKb = formatSizeKb(parsedVideo, chosen);
          renderAll();
          setStatus("idle", "");
        } catch (err) {
          setStatus("error", err && err.message ? err.message : String(err));
        } finally {
          setBusy(false);
        }
      });
    });

    el.themeGroup.querySelectorAll(".segmented-btn").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const theme = btn.dataset.themeChoice;
        if (state.busy || state.config.theme === theme) return;
        state.config.theme = theme;
        renderControls();
        try {
          await callBackend("preview_theme", { theme });
        } catch (err) {
          setStatus("error", err && err.message ? err.message : String(err));
        }
      });
    });

    el.clearUsageBtn.addEventListener("click", () => {
      clearUsageHistory();
    });

    el.extList.addEventListener("keydown", (event) => {
      const items = [...el.extList.querySelectorAll(".ext-item")];
      const index = items.indexOf(document.activeElement);
      const next = { ArrowDown: index + 1, ArrowUp: index - 1, Home: 0, End: items.length - 1 }[event.key];
      if (index < 0 || next === undefined) return;
      event.preventDefault();
      items[next]?.focus();
      items[next]?.click();
    });

    el.extSearch.addEventListener("input", () => {
      state.searchQuery = el.extSearch.value;
      renderExtensionList();
    });

    el.resetExtBtn.addEventListener("click", () => {
      const ext = state.selectedExt;
      if (!ext) return;
      const defaults = getDefaultTargets(ext);
      state.rowOrder[ext] = [...defaults];
      syncFormatsEntry(ext, new Set(defaults));
      renderExtensionList();
      renderTargetList();
      // The button is disabled now.
      el.targetList.querySelector(".target-row")?.focus();
    });

    el.saveBtn.addEventListener("click", () => {
      saveSettings();
    });

    el.reregisterBtn.addEventListener("click", () => {
      reregisterMenu(false);
    });

    el.statusRetryBtn.addEventListener("click", () => {
      reregisterMenu(true);
    });

    window.addEventListener("keydown", (event) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
        event.preventDefault();
        saveSettings();
      }
    });
  }

  function initDependencies() {
    const panel = document.getElementById("dependencies");
    panel.hidden = state.platform !== "windows";
    if (panel.hidden) return;

    const tools = { ffmpeg: "FFmpeg", pdfium: "PDFium" };
    panel.setAttribute("aria-labelledby", "dep-title");
    panel.innerHTML = `
      <div class="section-header">
        <div class="section-title-group">
          <h2 id="dep-title" data-i18n="ui-dep-tools"></h2>
        </div>
        <button type="button" class="btn btn-subtle btn-sm" id="dep-refresh" data-i18n="ui-dep-refresh"></button>
      </div>
      <div class="dep-list">
        ${Object.entries(tools).map(([id, name]) => `
          <div class="dep-row" id="dep-${id}">
            <div class="dep-copy">
              <strong id="dep-name-${id}">${name}</strong>
              <p data-i18n="ui-dep-${id}"></p>
              <div class="dep-progress" id="dep-progress-${id}" hidden>
                <p class="dep-progress-text"></p>
                <progress class="dep-progress-bar"></progress>
              </div>
              <details hidden>
                <summary data-i18n="ui-dep-location"></summary>
                <code></code>
              </details>
              <p class="dep-repair" hidden data-i18n="ui-dep-repair"></p>
            </div>
            <div class="dep-side">
              <span aria-live="polite" aria-atomic="true"><span class="sr-only">${name}: </span><span class="dep-status"></span></span>
              <button hidden type="button" class="btn btn-subtle btn-sm" id="install-${id}"
                aria-labelledby="install-${id} dep-name-${id}" data-i18n="ui-dep-install-${id}"></button>
            </div>
          </div>`).join("")}
      </div>
      <div class="dep-notice" role="status"></div>`;
    const refresh = panel.querySelector("#dep-refresh");
    const notice = panel.querySelector('[role="status"]');
    let progressTimer = null;
    let activeProgress = null;

    function label(node, key) {
      node.dataset.i18n = key ? "ui-dep-" + key : "";
      node.textContent = key ? t(node.dataset.i18n) : "";
    }

    function renderProgress() {
      const lang = normalizeLangCode(state.config.language);
      for (const id of Object.keys(tools)) {
        const wrap = panel.querySelector("#dep-progress-" + id);
        if (!activeProgress || activeProgress.id !== id) {
          wrap.hidden = true;
          continue;
        }
        wrap.hidden = false;
        const textEl = wrap.querySelector(".dep-progress-text");
        const bar = wrap.querySelector(".dep-progress-bar");
        const stage = activeProgress.stage;
        const stageKey = ["download", "verify", "unpack"].includes(stage)
          ? "ui-dep-stage-" + stage
          : "ui-dep-installing";
        const stageLabel = t(stageKey);
        const done = Number(activeProgress.done);
        const total = Number(activeProgress.total);
        if (Number.isFinite(total) && total > 0 && Number.isFinite(done) && done >= 0) {
          bar.max = total;
          bar.value = Math.min(done, total);
          if (stage === "download") {
            textEl.textContent = `${stageLabel} · ${formatBytes(done, lang)} / ${formatBytes(total, lang)}`;
          } else {
            const pct = Math.min(100, Math.round((done / total) * 100));
            textEl.textContent = `${stageLabel} · ${pct}%`;
          }
        } else {
          bar.max = 1;
          bar.removeAttribute("value");
          if (stage === "download" && Number.isFinite(done) && done > 0) {
            textEl.textContent = `${stageLabel} · ${formatBytes(done, lang)}`;
          } else {
            textEl.textContent = stage ? `${stageLabel}…` : stageLabel;
          }
        }
        bar.setAttribute("aria-label", textEl.textContent);
      }
    }

    async function check(installId) {
      if (refresh.disabled) return;
      const focused = panel.contains(document.activeElement);
      panel.querySelectorAll("button").forEach((btn) => { btn.disabled = true; });
      let result = "";
      if (installId) {
        label(notice, "installing");
        let polling = true;
        activeProgress = { id: installId, stage: "", done: 0, total: 0 };
        renderProgress();
        const pollProgress = async () => {
          if (!polling) return;
          try {
            const p = await callBackend("dependency_progress");
            if (!polling) return;
            if (p && typeof p === "object" && p.id === installId) {
              activeProgress = p;
              renderProgress();
            }
          } catch {
            // Optional progress polling must never interrupt installation.
          }
          if (polling) {
            progressTimer = setTimeout(pollProgress, 150);
          }
        };
        progressTimer = setTimeout(pollProgress, 50);
        try {
          await callBackend("install_dependency", { id: installId });
        } catch (err) {
          result = String(err) === "cancelled" ? "cancelled" : "failed";
        } finally {
          polling = false;
          if (progressTimer !== null) {
            clearTimeout(progressTimer);
            progressTimer = null;
          }
          activeProgress = null;
          renderProgress();
        }
      }
      label(notice, "checking");
      let items = [];
      try {
        items = await callBackend("dependency_status");
      } catch {
        result = "unavailable";
      }
      for (const id of Object.keys(tools)) {
        const item = items.find((entry) => entry.id === id);
        const row = panel.querySelector("#dep-" + id);
        const status = item?.status || "";
        row.dataset.status = status;
        label(row.querySelector(".dep-status"), status);
        row.querySelector("button").hidden = status !== "missing";
        row.querySelector("details").hidden = !item?.path || status === "missing";
        row.querySelector("code").textContent = item?.path || "";
        row.querySelector(".dep-repair").hidden = status !== "invalid";
      }
      label(notice, result);
      panel.querySelectorAll("button").forEach((btn) => { btn.disabled = false; });
      const install = installId && panel.querySelector("#install-" + installId);
      if (focused && document.activeElement === document.body) (install && !install.hidden ? install : refresh).focus();
    }

    refresh.addEventListener("click", () => check());
    for (const id of Object.keys(tools)) {
      panel.querySelector("#install-" + id).addEventListener("click", () => check(id));
    }
    panel.addEventListener("dependencies-language", renderProgress);
    applyTranslations();
    // Verifying the tools reads about 100 MB, so wait until they are in view.
    panel.addEventListener("dependencies-show", () => check(), { once: true });
  }

  async function initReport() {
    const button = document.getElementById("report-open");
    const details = document.getElementById("report-details");
    document.getElementById("report").hidden = false;
    button.addEventListener("click", async () => {
      const hadFocus = document.activeElement === button;
      button.disabled = true;
      try {
        await callBackend("report_open");
        if (el.statusText.textContent === t("ui-report-error")) setStatus("idle", "");
      } catch {
        setStatus("error", t("ui-report-error"));
      } finally {
        button.disabled = false;
        if (hadFocus && document.activeElement === document.body) button.focus();
      }
    });
    try {
      const { version, windows } = await callBackend("report_details");
      details.textContent = ["fliQ " + version, windows].filter(Boolean).join(" · ");
      button.disabled = false;
    } catch {
      // Never open a report without showing what it contains.
      details.dataset.i18n = "ui-report-error";
      details.textContent = t("ui-report-error");
    }
  }

  // The window hands over what the page shows first. After a reload that copy is
  // old, so the page asks again.
  function firstState() {
    const first = window.__FLIQ_FIRST__;
    delete window.__FLIQ_FIRST__;
    return performance.getEntriesByType("navigation")[0]?.type === "navigate" ? first : undefined;
  }

  async function init() {
    setBusy(true);
    bindEvents();
    try {
      const first = firstState();
      const initialState = first?.state ?? await callBackend("get_state");
      applyBackendState(initialState, true);

      const isWindows = state.platform === "windows";
      const opsLink = el.navLinks.find((node) => node.dataset.view === "operations");
      const toolsLink = el.navLinks.find((node) => node.dataset.view === "tools");
      if (opsLink) opsLink.hidden = !isWindows;
      if (toolsLink) toolsLink.hidden = !isWindows;

      let hashRoute = resolveHash(window.location.hash);
      let initialBatches = null;
      if (isWindows && !hashRoute) {
        try {
          const list = first?.batches ?? await callBackend("activity_list");
          if (Array.isArray(list)) initialBatches = list;
        } catch {
          initialBatches = null;
        }
        // The user may have chosen a view while the history was loading.
        hashRoute = resolveHash(window.location.hash);
      }

      const hasOperations = Array.isArray(initialBatches) && initialBatches.some((b) => b && typeof b === "object");
      const startView = hashRoute
        ? hashRoute.view
        : (isWindows && hasOperations ? "operations" : "conversion");

      initDependencies();
      if (isWindows) {
        document.getElementById("activity").hidden = false;
        const updates = document.getElementById("updates");
        updates.hidden = false;
        window.initUpdates(updates, callBackend, t);
        document.getElementById("report").hidden = false;
      }

      showView(startView, { targetId: hashRoute?.targetId, updateHash: false });

      if (isWindows) {
        window.initActivity(document.getElementById("activity"), callBackend, t, initialBatches);
      }
      setBusy(false);
      setStatus("idle", "");
      if (isWindows) initReport();
    } catch (err) {
      showView("conversion");
      renderAll();
      setStatus("error", err && err.message ? err.message : String(err));
    }
  }

  document.addEventListener("DOMContentLoaded", init);
})();
