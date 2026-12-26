(() => {
  "use strict";

  const first = window.__FLIQ_CUSTOM__;
  const invoke = (...args) => window.__TAURI__.core.invoke(...args);
  const $ = id => document.getElementById(id);
  const text = key => first.strings[`ui-custom-${key}`] ?? key;
  const turkish = first.language === "tr";

  // The pixels match Ratio::pixels in src/convert/aspect.rs.
  const RATIOS = [
    ["9:16", 1080, 1920, "story"],
    ["4:5", 1080, 1350, "feed"],
    ["3:4", 1080, 1440, "grid"],
    ["2:3", 1000, 1500, "pin"],
    ["1:1", 1080, 1080, "square"],
    ["16:9", 1920, 1080, "wide"],
    ["4:3", 1440, 1080, "classic"],
    ["3:2", 1620, 1080, "photo"],
  ];
  const FILLS = ["crop", "blur", "white", "black"];
  // A little below what each service accepts. Mail grows by a third on the way.
  const LIMITS = {
    pictures: [["whatsapp", 5000], ["discord", 19000], ["mail", 2000]],
    videos: [["whatsapp", 15000], ["discord", 19000], ["mail", 18000]],
  };
  const TITLES = {
    aspect: "aspect", resize: "resize", "fit-size": "fit", "fit-video": "fit", pages: "pages",
    shrink: "shrink", lock: "lock", unlock: "unlock", text: "text",
  };
  const PANELS = { "fit-size": "fit", "fit-video": "fit", lock: "password", unlock: "password" };

  let files = first.files;
  let section = null;
  let edited = false;
  let picture = null;

  const sizeText = kb => {
    if (kb < 1000 || kb % 10) return `${kb} KB`;
    const mb = String(kb / 1000);
    return `${turkish ? mb.replace(".", ",") : mb} MB`;
  };

  /** Kilobytes, or null. A number without a unit means KB. */
  const parseSize = raw => {
    const match = /^(\d+(?:[.,]\d+)?)\s*(kb|mb)?$/i.exec(raw.trim());
    if (!match) return null;
    const value = Number(match[1].replace(",", "."));
    const kb = Math.round(match[2]?.toLowerCase() === "mb" ? value * 1000 : value);
    return kb >= 1 && kb <= 10_000_000 ? kb : null;
  };

  const remember = (key, value) => {
    try { localStorage.setItem(`custom-${key}`, value); } catch { /* only a convenience */ }
  };
  const recall = (key, allowed, fallback) => {
    try {
      const value = localStorage.getItem(`custom-${key}`);
      return allowed.includes(value) ? value : fallback;
    } catch {
      return fallback;
    }
  };

  const element = (tag, properties = {}, ...children) => {
    const node = Object.assign(document.createElement(tag), properties);
    node.append(...children);
    return node;
  };

  /** A rectangle with the proportions of the format. */
  const icon = (w, h) => {
    const scale = 19 / Math.max(w, h);
    const [a, b] = [w * scale, h * scale];
    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    const rect = document.createElementNS(svg.namespaceURI, "rect");
    for (const [name, value] of Object.entries({ x: 12 - a / 2, y: 12 - b / 2, width: a, height: b, rx: 1.5 })) {
      rect.setAttribute(name, value.toFixed(2));
    }
    svg.append(rect);
    return svg;
  };

  const ratio = () => RATIOS.find(r => r[0] === document.querySelector("[name=ratio]:checked").value);
  const fill = () => $("fills").querySelector("[aria-pressed=true]").value;

  function showFrame() {
    const [, w, h] = ratio();
    const scale = Math.min(148 / w, 230 / h);
    const frame = $("frame");
    frame.style.width = `${Math.round(w * scale)}px`;
    frame.style.height = `${Math.round(h * scale)}px`;
    frame.dataset.fill = fill();
    $("frame-front").hidden = !picture;
    $("frame-back").hidden = !picture || fill() !== "blur";
    $("frame-size").textContent = $("full").checked && !files.videos ? "" : `${w} × ${h}`;
  }

  function buildRatios() {
    const chosen = recall("ratio", RATIOS.map(r => r[0]), "9:16");
    let group = null;
    for (const [name, w, h, use] of RATIOS) {
      const shape = w < h ? "portrait" : w > h ? "landscape" : "square";
      if (shape !== group) {
        group = shape;
        $("ratios").append(element("p", { className: "ratio-group", textContent: text(shape) }));
      }
      const input = element("input", { type: "radio", name: "ratio", value: name, checked: name === chosen });
      input.addEventListener("change", showFrame);
      $("ratios").append(element("label", { className: "ratio" },
        input,
        icon(w, h),
        element("span", { className: "ratio-name", textContent: name }),
        element("span", { className: "ratio-use", textContent: text(`use-${use}`), title: text(`use-${use}`) }),
        element("small", { textContent: `${w} × ${h}` })));
    }
    const filled = recall("fill", FILLS, "crop");
    for (const name of FILLS) {
      const button = element("button", { type: "button", className: "segmented-btn", value: name, textContent: text(`fill-${name}`) });
      button.setAttribute("aria-pressed", String(name === filled));
      button.addEventListener("click", () => {
        for (const other of $("fills").children) other.setAttribute("aria-pressed", String(other === button));
        showFrame();
      });
      $("fills").append(button);
    }
  }

  function presets(box, input, list) {
    const mark = () => {
      for (const button of box.children) button.setAttribute("aria-pressed", String(button.value === input.value));
    };
    box.replaceChildren(...list.map(([label, value]) => {
      const button = element("button", { type: "button", className: "btn btn-secondary btn-sm", value });
      button.append(label);
      if (label !== value) button.append(element("small", { textContent: value }));
      button.addEventListener("click", () => {
        input.value = value;
        input.removeAttribute("aria-invalid");
        edited = true;
        mark();
      });
      return button;
    }));
    input.oninput = () => {
      input.removeAttribute("aria-invalid");
      mark();
    };
    mark();
  }

  function status(message, error = true) {
    $("status").textContent = message;
    $("status").classList.toggle("error", error);
  }

  function open(name, focus = false) {
    section = name;
    for (const tab of $("nav").children) {
      const current = tab.dataset.section === name;
      tab.setAttribute("aria-selected", String(current));
      tab.tabIndex = current ? 0 : -1;
      if (current && focus) tab.focus();
    }
    const panel = `panel-${PANELS[name] ?? name}`;
    for (const node of document.querySelectorAll(".custom-panel")) node.hidden = node.id !== panel;
    $(panel)?.setAttribute("aria-labelledby", `tab-${name}`);
    $("again-row").hidden = name !== "lock";
    if (name === "lock" || name === "unlock") $("password-hint").textContent = text(`${name}-hint`);
    status(text("copy-hint"), false);
  }

  function show(next) {
    files = next;
    const [name = "", ...others] = files.names;
    $("file-name").textContent = name;
    $("file-name").title = [name, ...others].join("\n");
    $("file-more").hidden = files.count < 2;
    $("file-more").textContent = text("more").replace(/\{\s*\$?count\s*\}/, files.count - 1);
    $("nav").replaceChildren(...files.sections.map(key => {
      const tab = element("button", { type: "button", className: "nav-link", id: `tab-${key}`, textContent: text(TITLES[key]) });
      tab.setAttribute("role", "tab");
      tab.setAttribute("aria-controls", `panel-${PANELS[key] ?? key}`);
      tab.dataset.section = key;
      tab.addEventListener("click", () => open(key));
      return tab;
    }));
    $("mixed").hidden = files.sections.length > 0;
    $("start").disabled = files.sections.length === 0;
    $("full-row").hidden = files.videos;
    $("video-hint").hidden = !files.videos;

    const limits = LIMITS[files.videos ? "videos" : "pictures"];
    const kept = $("limit").value;
    $("limit").replaceChildren(
      element("option", { value: "", textContent: text("limit-none") }),
      ...limits.map(([key, kb]) => element("option", { value: String(kb), textContent: `${text(key)} · ${sizeText(kb)}` })),
      element("option", { value: "other", textContent: text("other") }));
    if ([...$("limit").options].some(option => option.value === kept)) $("limit").value = kept;
    if (!edited) $("fit").value = sizeText(files.videos ? first.video_target_kb : first.target_kb);
    presets($("fit-presets"), $("fit"), limits.map(([key, kb]) => [text(key), sizeText(kb)]));

    open(files.sections.includes(section) ? section : files.sections[0]);
    showFrame();
    loadPreview();
  }

  async function loadPreview() {
    const version = files.version;
    let url = null;
    try {
      const bytes = await invoke("custom_preview");
      url = URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type: "image/png" }));
    } catch { /* Explorer has no picture for this file. */ }
    if (version !== files.version) {
      if (url) URL.revokeObjectURL(url);
      return;
    }
    if (picture) URL.revokeObjectURL(picture);
    picture = url;
    for (const id of ["frame-front", "frame-back"]) {
      if (url) $(id).src = url;
      else $(id).removeAttribute("src");
    }
    showFrame();
  }

  function wrong(input, message = text("invalid")) {
    input.setAttribute("aria-invalid", "true");
    input.focus();
    status(message);
    return null;
  }

  /** What to do, as the Choice type in src/custom.rs, or null after a message. */
  function choice() {
    switch (section) {
      case "aspect": {
        let limit = null;
        if ($("limit").value === "other") {
          limit = parseSize($("limit-other").value);
          if (!limit) return wrong($("limit-other"));
        } else if ($("limit").value) {
          limit = Number($("limit").value);
        }
        remember("ratio", ratio()[0]);
        remember("fill", fill());
        return { action: "aspect", ratio: ratio()[0], fill: fill(), full: $("full").checked && !files.videos, limit_kb: limit };
      }
      case "resize": {
        const size = $("resize").value.trim().replace(/\s*[x×*]\s*/i, "x").replace(/^%\s*(\d+)$/, "$1%");
        return size ? { action: "resize", size } : wrong($("resize"));
      }
      case "fit-size":
      case "fit-video": {
        const kb = parseSize($("fit").value);
        return kb ? { action: section, kb } : wrong($("fit"));
      }
      case "pages":
        return { action: "extract-pages", pages: $("pages").value.trim() };
      case "lock":
        if (!$("password").value) return wrong($("password"));
        if ($("password").value !== $("again").value) return wrong($("again"), text("password-differs"));
        return { action: "lock-pdf", password: $("password").value };
      case "unlock":
        return $("password").value ? { action: "unlock-pdf", password: $("password").value } : wrong($("password"));
      case "shrink":
        return { action: "compress-pdf" };
      case "text":
        return { action: "extract-text" };
      default:
        return null;
    }
  }

  async function start(event) {
    event.preventDefault();
    if ($("start").disabled) return;
    const chosen = choice();
    if (!chosen) return;
    $("start").disabled = true;
    try {
      await invoke("custom_start", { choice: chosen });
    } catch (error) {
      $("start").disabled = false;
      if (error !== "invalid") return status(`${text("failed")} ${error}`);
      const input = { aspect: "limit-other", resize: "resize", pages: "pages", lock: "password", unlock: "password" }[section] ?? "fit";
      wrong($(input));
    }
  }

  document.documentElement.lang = first.language;
  document.title = text("title");
  for (const node of document.querySelectorAll("[data-text]")) node.textContent = text(node.dataset.text);
  for (const node of document.querySelectorAll("[data-label]")) node.setAttribute("aria-label", text(node.dataset.label));
  buildRatios();
  $("resize").value = first.resize;
  $("pages").value = first.pages;
  presets($("resize-presets"), $("resize"), ["3840x2160", "1920x1080", "1280x720", "50%", "25%"].map(size => [size, size]));

  $("form").addEventListener("submit", start);
  $("cancel").addEventListener("click", () => invoke("custom_close"));
  $("full").addEventListener("change", showFrame);
  $("limit").addEventListener("change", () => {
    $("limit-other").hidden = $("limit").value !== "other";
    if (!$("limit-other").hidden) $("limit-other").select();
  });
  $("reveal").addEventListener("change", () => {
    for (const id of ["password", "again"]) $(id).type = $("reveal").checked ? "text" : "password";
  });
  for (const id of ["password", "again", "pages", "limit-other"]) {
    $(id).addEventListener("input", () => $(id).removeAttribute("aria-invalid"));
  }
  $("fit").addEventListener("input", () => { edited = true; });
  $("nav").addEventListener("keydown", event => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (!step) return;
    event.preventDefault();
    const all = files.sections;
    open(all[(all.indexOf(section) + step + all.length) % all.length], true);
  });
  document.addEventListener("keydown", event => {
    if (event.key === "Escape") invoke("custom_close");
  });

  show(files);
  // Explorer hands over a large selection file by file.
  setInterval(async () => {
    const next = await invoke("custom_files", { version: files.version }).catch(() => null);
    if (next) show(next);
  }, 400);
})();
