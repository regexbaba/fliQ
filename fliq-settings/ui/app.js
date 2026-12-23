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
    "ui-subtitle": "Configure conversion quality, behavior, and context menu formats",
    "ui-section-quality": "Quality & Performance",
    "ui-jpeg-quality": "JPEG quality",
    "ui-webp-quality": "WebP quality",
    "ui-webp-lossless": "Lossless WebP",
    "ui-nav-behavior": "General",
    "ui-nav-quality": "Quality",
    "ui-nav-formats": "Formats",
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
    "ui-activity-empty": "No recent Explorer operations.",
    "ui-activity-running": "In progress",
    "ui-activity-completed": "Completed",
    "ui-activity-failed": "Failed",
    "ui-activity-skipped": "Skipped",
    "ui-activity-interrupted": "Interrupted",
    "ui-activity-undo": "Undo",
    "ui-activity-confirm": "Keep as .fliq-undo",
    "ui-activity-cancel": "Cancel",
    "ui-activity-undone": "Undone",
    "ui-activity-error": "Could not update operation history. Try again.",
    "ui-activity-changed": "Cannot undo. Check whether the output changed, is in use, or already has a backup.",
    "ui-activity-clear": "Clear history",
    "ui-activity-progress": "Progress",
    "ui-activity-hint": "Undo renames the output with a .fliq-undo extension in the same folder. Originals stay unchanged.",
    "ui-dep-tools": "Optional tools",
    "ui-dep-refresh": "Check again",
    "ui-dep-ffmpeg": "Video and audio conversion, video compression",
    "ui-dep-pdfium": "Render, merge, split and extract PDF pages",
    "ui-dep-ready": "Verified",
    "ui-dep-missing": "Not installed",
    "ui-dep-invalid": "Verification failed",
    "ui-dep-repair": "Check folder permissions and move the damaged folder aside, then check again.",
    "ui-dep-location": "Installation folder",
    "ui-dep-install": "Install",
    "ui-dep-checking": "Checking local files…",
    "ui-dep-installing": "Approve the Windows notification to start the download. Please wait while the tool installs.",
    "ui-dep-cancelled": "Installation cancelled.",
    "ui-dep-failed": "Installation failed. Check Windows notifications, network access and folder permissions, then try again.",
    "ui-dep-unavailable": "Could not check local files. Try again.",
    "ui-media-tools": "Video & PDF",
    "ui-video-quality": "Video quality",
    "ui-small": "Small file",
    "ui-balanced": "Balanced",
    "ui-high": "High quality",
    "ui-video-kb": "Video limit (KB)",
    "ui-video-hint": "25,000 KB = 25 MB",
    "ui-pdf-pages": "PDF pages to extract",
    "ui-pdf-hint": "Example 1,3-5. Numbering starts at 1.",
    "ui-invalid-pages": "Enter page numbers or ascending ranges, e.g. 1,3-5.",
    "ui-invalid-video": "Enter a video limit between 1 and 10000000 KB.",
    "ui-profiles": "Image profiles",
    "ui-profile-hint": "Static JPEG, PNG and WebP. Saves a new copy without metadata. Re-register to update the classic Windows menu.",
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
    "ui-resize-hint": "Maximum width × height in pixels, or 1–100%. Never enlarges.",
    "ui-target-kb": "File size limit (KB)",
    "ui-target-hint": "1,000 KB = 1 MB. May reduce resolution.",
    "ui-invalid-size": "Enter 1–100% or a box up to 65535x65535, and 1–1000000 KB.",
    "ui-compress-jpeg-quality": "Compress JPEG quality",
    "ui-performance-mode": "Resource usage",
    "ui-mode-eco": "Eco",
    "ui-mode-balanced": "Balanced",
    "ui-mode-performance": "Performance",
    "ui-mode-hint": "Controls concurrency and video threads. Performance tries GPU encoding first for video compression.",
    "ui-max-threads": "Max threads",
    "ui-max-threads-hint": "0 lets the resource profile choose the limit",
    "ui-section-behavior": "Behavior & Language",
    "ui-notifications": "Desktop notifications",
    "ui-adaptive-ordering": "Adaptive ordering",
    "ui-adaptive-hint": "Sort menu targets by your local conversion frequency",
    "ui-clear-usage": "Reset usage history",
    "ui-language": "Language",
    "ui-section-formats": "Context Menu Formats",
    "ui-formats-hint": "Enable targets and drag rows to set their menu order per extension",
    "ui-reset-extension": "Reset order",
    "ui-uses-label": "uses",
    "ui-save": "Save settings",
    "ui-reregister": "Re-register menu",
    "ui-saved": "Settings saved.",
    "ui-reregistered": "Context menu re-registered.",
    "ui-usage-cleared": "Usage history cleared."
  };

  const EXTENSION_GROUPS = [
    { id: "images", exts: ["webp", "png", "jpg", "gif", "bmp", "tiff", "ico", "svg", "heic"] },
    { id: "video", exts: ["mp4", "mov", "mkv", "avi", "webm"] },
    { id: "audio", exts: ["wav", "flac", "m4a", "ogg", "mp3"] },
    { id: "documents", exts: ["md", "docx", "odt", "pptx", "xlsx", "pdf", "csv"] }
  ];

  const PLATFORM_LABELS = {
    windows: "WINDOWS",
    macos: "MACOS",
    linux: "LINUX"
  };

  const PERFORMANCE_MODES = new Set(["eco", "balanced", "performance"]);

  const state = {
    config: {
      jpeg_quality: 90,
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
      adaptive_ordering: false,
      formats: {}
    },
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
    platformBadge: document.getElementById("platform-badge"),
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
    languageGroup: document.getElementById("language-group"),
    extSearch: document.getElementById("ext-search"),
    extList: document.getElementById("ext-list"),
    selectedExtBadge: document.getElementById("selected-ext-badge"),
    selectedExtActions: document.getElementById("selected-ext-actions"),
    resetExtBtn: document.getElementById("reset-ext-btn"),
    targetList: document.getElementById("target-list"),
    statusBanner: document.getElementById("status-banner"),
    statusText: document.getElementById("status-text"),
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

  function setStatus(tone, message) {
    el.statusBanner.dataset.tone = tone;
    el.statusText.textContent = message || "";
  }

  // Rebuilt lists replace their nodes, so focus is remembered as a selector.
  function focusedSelector() {
    const node = document.activeElement;
    if (!node || node === document.body) return "";
    if (node.id) return "#" + node.id;
    if (node.dataset.lang) return `[data-lang="${node.dataset.lang}"]`;
    if (node.dataset.ext) return `.ext-item[data-ext="${node.dataset.ext}"]`;
    const row = node.closest(".target-row");
    if (row) {
      const control = ["target-check", "move-up", "move-down"].find(name => node.classList.contains(name));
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
    // At the end of the list one arrow is disabled. Continue on the other one.
    if (node?.disabled) node = node.parentElement.querySelector("button:not(:disabled)");
    node?.focus();
  }

  let focusBeforeWork = "";
  function setBusy(isBusy) {
    if (isBusy) focusBeforeWork = focusedSelector();
    state.busy = isBusy;
    document.getElementById("app-main").inert = isBusy;
    el.saveBtn.disabled = isBusy;
    el.reregisterBtn.disabled = isBusy;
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
  }

  function isCustomizedExt(ext) {
    return Boolean(
      state.config.formats &&
      Object.prototype.hasOwnProperty.call(state.config.formats, ext)
    );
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

    const size = state.config.resize.trim().replace(/^%(\d+)$/, "$1%").replace(/[X×]/, "x");
    const box = /^(\d{1,5})[xX×](\d{1,5})$/.exec(size);
    const valid = box ? box.slice(1).every(n => Number(n) > 0 && Number(n) <= 65535)
      : /^(?:[1-9]\d?|100)%$/.test(size);
    const names = new Set();
    const profiles = state.config.profiles.map(p => {
      const name = p.name.trim();
      const key = name.toLowerCase();
      const inRange = (n, max) => Number.isInteger(n) && n >= 1 && n <= max;
      const quality = p.format === "png" ? 100 : Number(p.quality);
      if (!name || names.has(key) || !inRange(Number(p.width), 65535) ||
          !inRange(Number(p.height), 65535) || !inRange(quality, 100)) {
        throw new Error(t("ui-profile-error"));
      }
      names.add(key);
      return { ...p, name, width: Number(p.width), height: Number(p.height), quality };
    });
    const videoKb = Number(state.config.video_target_kb);
    if (!Number.isInteger(videoKb) || videoKb < 1 || videoKb > 10000000) {
      throw new Error(t("ui-invalid-video"));
    }
    const pages = state.config.pdf_pages.trim().replace(/\s*([,-])\s*/g, "$1");
    if (!pages.split(",").every(part => {
      const range = /^([1-9]\d*)(?:-([1-9]\d*))?$/.exec(part);
      return range && Number(range[2] || range[1]) >= Number(range[1]) &&
        Number(range[2] || range[1]) <= 65535;
    })) throw new Error(t("ui-invalid-pages"));
    const kb = Number(state.config.target_kb);
    if (!valid || !Number.isInteger(kb) || kb < 1 || kb > 1000000) {
      throw new Error(t("ui-invalid-size"));
    }
    return {
      jpeg_quality: clampInt(state.config.jpeg_quality, 1, 100, 90),
      webp_quality: clampInt(state.config.webp_quality, 0, 100, 85),
      webp_lossless: Boolean(state.config.webp_lossless),
      resize: size,
      video_quality: state.config.video_quality,
      profiles,
      video_target_kb: videoKb,
      pdf_pages: pages,
      target_kb: Number(state.config.target_kb),
      compress_jpeg_quality: clampInt(state.config.compress_jpeg_quality, 1, 100, 82),
      performance_mode: normalizePerformanceMode(state.config.performance_mode),
      max_threads: clampInt(state.config.max_threads, 0, 64, 0),
      notifications: Boolean(state.config.notifications),
      language: state.config.language || "en",
      adaptive_ordering: Boolean(state.config.adaptive_ordering),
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
        performance_mode: normalizePerformanceMode(payload.config.performance_mode ?? state.config.performance_mode),
        profiles: payload.config.profiles || [],
        formats: payload.config.formats ? { ...payload.config.formats } : {}
      };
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

    renderAll();
  }

  function renderControls() {
    el.jpegQuality.value = String(state.config.jpeg_quality);
    el.jpegQualityValue.textContent = String(state.config.jpeg_quality);

    el.webpQuality.value = String(state.config.webp_quality);
    el.webpQualityValue.textContent = String(state.config.webp_quality);

    el.webpLossless.checked = Boolean(state.config.webp_lossless);

    el.resize.value = state.config.resize;
    el.videoQuality.value = state.config.video_quality;
    el.videoKb.value = state.config.video_target_kb;
    el.pdfPages.value = state.config.pdf_pages;
    el.targetKb.value = String(state.config.target_kb);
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

    if (state.platform) {
      el.platformBadge.textContent = PLATFORM_LABELS[state.platform] || state.platform;
      el.platformBadge.hidden = false;
    } else {
      el.platformBadge.hidden = true;
    }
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
    const listed = groups.some(group => group.exts.includes(state.selectedExt));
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
    el.resetExtBtn.disabled = arraysEqual(order, getDefaultTargets(ext));

    if (Array.isArray(entry.actions)) {
      for (const action of entry.actions) {
        const chip = document.createElement("span");
        chip.className = "action-chip";
        chip.textContent = state.strings["ui-action-" + action] || action;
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

      // Target format badge
      const badge = document.createElement("span");
      badge.className = "target-badge";
      badge.textContent = target.toUpperCase();

      // Local usage count badge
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
      row.querySelectorAll("[data-i18n]").forEach(node => { node.textContent = t(node.dataset.i18n); });
      row.querySelectorAll("input, select").forEach(field => {
        field.value = profile[field.name];
        field.addEventListener("input", () => {
          profile[field.name] = field.value;
          quality.disabled = profile.format === "png";
          nameRow();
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
        document.getElementById("profile-add").focus();
      });
      list.append(row);
    });
  }

  function renderAll() {
    renderProfiles();
    applyTranslations();
    document.getElementById("updates").dispatchEvent(new Event("updates-language"));
    document.getElementById("activity").dispatchEvent(new Event("activity-language"));
    renderControls();
    renderExtensionList();
    renderTargetList();
  }

  async function saveSettings(successKey = "ui-saved") {
    if (state.busy) return;
    setBusy(true);
    setStatus("working", t("ui-working"));
    try {
      const updated = await callBackend("save_config", { config: buildConfigPayload() });
      applyBackendState(updated, false);
      setStatus("success", t(successKey));
    } catch (err) {
      setStatus("error", err && err.message ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function reregisterMenu() {
    if (state.busy) return;
    setBusy(true);
    setStatus("working", t("ui-working"));
    try {
      const result = await callBackend("reregister_menu", { config: buildConfigPayload() });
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
      setStatus("error", err && err.message ? err.message : String(err));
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
    document.getElementById("profile-add").addEventListener("click", () => {
      const id = "custom-" + Array.from(crypto.getRandomValues(new Uint8Array(6)),
        n => n.toString(16).padStart(2, "0")).join("");
      state.config.profiles.push({ id, name: "", format: "webp", width: 1920, height: 1080, quality: 80 });
      renderProfiles();
      document.querySelector("#profile-list > :last-child input").focus();
    });
    // Native HTML dragging is enabled, but external drops must never navigate away.
    document.addEventListener("dragover", (event) => event.preventDefault());
    document.addEventListener("drop", (event) => {
      event.preventDefault();
      endDrag();
    });

    el.jpegQuality.addEventListener("input", () => {
      const value = clampInt(el.jpegQuality.value, 1, 100, 90);
      state.config.jpeg_quality = value;
      el.jpegQualityValue.textContent = String(value);
    });

    el.webpQuality.addEventListener("input", () => {
      const value = clampInt(el.webpQuality.value, 0, 100, 85);
      state.config.webp_quality = value;
      el.webpQualityValue.textContent = String(value);
    });

    el.webpLossless.addEventListener("change", () => {
      state.config.webp_lossless = el.webpLossless.checked;
    });

    el.compressJpegQuality.addEventListener("input", () => {
      const value = clampInt(el.compressJpegQuality.value, 1, 100, 82);
      state.config.compress_jpeg_quality = value;
      el.compressJpegQualityValue.textContent = String(value);
    });

    el.resize.addEventListener("input", () => { state.config.resize = el.resize.value; });
    el.videoQuality.addEventListener("change", () => { state.config.video_quality = el.videoQuality.value; });
    el.videoKb.addEventListener("input", () => { state.config.video_target_kb = el.videoKb.value; });
    el.pdfPages.addEventListener("input", () => { state.config.pdf_pages = el.pdfPages.value; });
    el.targetKb.addEventListener("input", () => { state.config.target_kb = el.targetKb.value; });

    el.performanceMode.addEventListener("change", () => {
      state.config.performance_mode = normalizePerformanceMode(el.performanceMode.value);
    });

    el.maxThreads.addEventListener("input", () => {
      if (el.maxThreads.value.trim() === "") return;
      state.config.max_threads = clampInt(el.maxThreads.value, 0, 64, state.config.max_threads);
    });

    el.maxThreads.addEventListener("change", () => {
      const value = clampInt(el.maxThreads.value, 0, 64, 0);
      state.config.max_threads = value;
      el.maxThreads.value = String(value);
    });

    el.notifications.addEventListener("change", () => {
      state.config.notifications = el.notifications.checked;
    });

    el.adaptiveOrdering.addEventListener("change", () => {
      state.config.adaptive_ordering = el.adaptiveOrdering.checked;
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
          renderAll();
          setStatus("idle", "");
        } catch (err) {
          setStatus("error", err && err.message ? err.message : String(err));
        } finally {
          setBusy(false);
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
      const enabled = new Set(getEnabledTargets(ext));
      state.rowOrder[ext] = [...getDefaultTargets(ext)];
      syncFormatsEntry(ext, enabled);
      renderExtensionList();
      renderTargetList();
      // The button is disabled now.
      el.targetList.querySelector(".target-row")?.focus();
    });

    el.saveBtn.addEventListener("click", () => {
      saveSettings("ui-saved");
    });

    el.reregisterBtn.addEventListener("click", () => {
      reregisterMenu();
    });

    window.addEventListener("keydown", (event) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
        event.preventDefault();
        saveSettings("ui-saved");
      }
    });
  }

  function initDependencies() {
    const panel = document.getElementById("dependencies");
    panel.hidden = state.platform !== "windows";
    if (panel.hidden) return;
    document.querySelector('a[href="#dependencies"]').hidden = false;

    const tools = { ffmpeg: "FFmpeg", pdfium: "PDFium" };
    panel.setAttribute("aria-labelledby", "dep-title");
    panel.innerHTML = `
      <div class="card-header">
        <h2 id="dep-title" data-i18n="ui-dep-tools"></h2>
        <button type="button" class="btn btn-secondary btn-sm" id="dep-refresh" data-i18n="ui-dep-refresh"></button>
      </div>
      <div class="card-body">
        ${Object.entries(tools).map(([id, name]) => `
          <div class="dep-row" id="dep-${id}">
            <div>
              <strong id="dep-name-${id}">${name}</strong>
              <p data-i18n="ui-dep-${id}"></p>
              <details hidden>
                <summary data-i18n="ui-dep-location"></summary>
                <code></code>
              </details>
              <p class="dep-repair" hidden data-i18n="ui-dep-repair"></p>
            </div>
            <span aria-live="polite" aria-atomic="true"><span class="sr-only">${name}: </span><span class="dep-status"></span></span>
            <button hidden type="button" class="btn btn-secondary btn-sm" id="install-${id}"
              aria-labelledby="install-${id} dep-name-${id}" data-i18n="ui-dep-install"></button>
          </div>`).join("")}
        <div role="status"></div>
      </div>`;
    const refresh = panel.querySelector("#dep-refresh");
    const notice = panel.querySelector('[role="status"]');
    function label(node, key) {
      node.dataset.i18n = key ? "ui-dep-" + key : "";
      node.textContent = key ? t(node.dataset.i18n) : "";
    }

    async function check(installId) {
      if (refresh.disabled) return;
      const focused = panel.contains(document.activeElement);
      panel.querySelectorAll("button").forEach(btn => { btn.disabled = true; });
      let result = "";
      if (installId) {
        label(notice, "installing");
        try {
          await callBackend("install_dependency", { id: installId });
        } catch (err) {
          result = String(err) === "cancelled" ? "cancelled" : "failed";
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
        const item = items.find(entry => entry.id === id);
        const row = panel.querySelector("#dep-" + id);
        const status = item?.status || "";
        row.dataset.status = status;
        label(row.querySelector(".dep-status"), status);
        row.querySelector("button").hidden = status !== "missing";
        row.querySelector("details").hidden = !item?.path;
        row.querySelector("code").textContent = item?.path || "";
        row.querySelector(".dep-repair").hidden = status !== "invalid";
      }
      label(notice, result);
      panel.querySelectorAll("button").forEach(btn => { btn.disabled = false; });
      const install = installId && panel.querySelector("#install-" + installId);
      if (focused && document.activeElement === document.body) (install && !install.hidden ? install : refresh).focus();
    }

    refresh.addEventListener("click", () => check());
    for (const id of Object.keys(tools)) {
      panel.querySelector("#install-" + id).addEventListener("click", () => check(id));
    }
    applyTranslations();
    check();
  }

  async function initReport() {
    const button = document.getElementById("report-open");
    const details = document.getElementById("report-details");
    document.getElementById("report").hidden = false;
    document.querySelector('a[href="#report"]').hidden = false;
    button.addEventListener("click", async () => {
      button.disabled = true;
      try {
        await callBackend("report_open");
        if (el.statusText.textContent === t("ui-report-error")) setStatus("idle", "");
      } catch {
        setStatus("error", t("ui-report-error"));
      } finally {
        button.disabled = false;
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

  async function init() {
    setBusy(true);
    bindEvents();
    try {
      const initialState = await callBackend("get_state");
      applyBackendState(initialState, true);
      initDependencies();
      if (state.platform === "windows") {
        const activity = document.getElementById("activity");
        activity.hidden = false;
        document.querySelector('a[href="#activity"]').hidden = false;
        window.initActivity(activity, callBackend, t);
        const updates = document.getElementById("updates");
        updates.hidden = false;
        document.querySelector('a[href="#updates"]').hidden = false;
        window.initUpdates(updates, callBackend, t);
      }
      setBusy(false);
      setStatus("idle", "");
      if (state.platform === "windows") initReport();
    } catch (err) {
      renderAll();
      setStatus("error", err && err.message ? err.message : String(err));
    }
  }

  document.addEventListener("DOMContentLoaded", init);
})();
