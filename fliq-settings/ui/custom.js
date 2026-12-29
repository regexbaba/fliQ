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
    shrink: "shrink", lock: "lock", unlock: "unlock", text: "text", combine: "combine", merge: "combine",
  };
  const PANELS = { "fit-size": "fit", "fit-video": "fit", lock: "password", unlock: "password", combine: "order", merge: "order" };

  let files = first.files;
  let section = null;
  let edited = false;
  let picture = null;
  let clicks = null;
  /** Size, file size and format of the first picture, once they are read. */
  let source = null;
  /** The side that was typed last. The other one follows it. */
  let side = "width";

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

  /** Buttons of which one is pressed. */
  const segments = (box, names, label, chosen, changed) => {
    box.replaceChildren(...names.map(name => {
      const button = element("button", { type: "button", className: "segmented-btn", value: name, textContent: text(label(name)) });
      button.setAttribute("aria-pressed", String(name === chosen));
      button.addEventListener("click", () => {
        for (const other of box.children) other.setAttribute("aria-pressed", String(other === button));
        changed();
      });
      return button;
    }));
  };
  const pressed = box => $(box).querySelector("[aria-pressed=true]").value;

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
  const fill = () => pressed("fills");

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
    segments($("fills"), FILLS, name => `fill-${name}`, recall("fill", FILLS, "crop"), showFrame);
  }

  /** A whole number of pixels, or null. */
  const pixels = id => {
    const value = Number($(id).value.trim());
    return Number.isInteger(value) && value >= 1 && value <= 65535 ? value : null;
  };
  const percent = () => {
    const value = Number(/^%?\s*(\d{1,3})\s*%?$/.exec($("size-percent").value.trim())?.[1]);
    return value >= 1 && value <= 400 ? value : null;
  };
  const byPercent = () => pressed("size-mode") === "percent";
  const locked = () => $("lock-ratio").checked;
  /** Whether the shown color belongs to the first file. */
  let found = false;
  const ownColor = () => $("own-color").getAttribute("aria-pressed") === "true";

  /** The Resize choice of src/custom.rs, or the field that needs another value. */
  function sizing() {
    let exact;
    let shape = null;
    if (byPercent()) {
      if (!percent()) return { wrong: $("size-percent") };
      exact = `${percent()}%`;
    } else if (locked()) {
      // One side alone, so that every file keeps its own proportions.
      if (!pixels(`size-${side}`)) return { wrong: $(`size-${side}`) };
      exact = side === "width" ? `${pixels("size-width")}x` : `x${pixels("size-height")}`;
    } else {
      for (const id of ["size-width", "size-height"]) if (!pixels(id)) return { wrong: $(id) };
      exact = `${pixels("size-width")}x${pixels("size-height")}`;
      shape = pressed("shapes") !== "color" ? pressed("shapes") : ownColor() ? "own-color" : $("shape-color").value;
    }
    const limit = limitOf("size-limit");
    if (limit.wrong) return limit;
    return { choice: { action: "resize", exact, shape, to: $("size-format").value || null, limit_kb: limit.kb } };
  }

  /** The size in pixels that the first file will have, as far as it is known. */
  function target() {
    if (byPercent()) {
      const p = percent();
      return source && p ? [source.width, source.height].map(v => Math.max(1, Math.round(v * p / 100))) : null;
    }
    const [w, h] = [pixels("size-width"), pixels("size-height")];
    return w && h ? [w, h] : null;
  }

  function follow() {
    if (!locked() || !source) return;
    const other = side === "width" ? "height" : "width";
    const value = pixels(`size-${side}`);
    $(`size-${other}`).value = value ? Math.max(1, Math.round(value * source[other] / source[side])) : "";
    $(`size-${other}`).removeAttribute("aria-invalid");
  }

  const bytesText = bytes => {
    if (bytes < 1000) return `${bytes} B`;
    const [value, unit] = bytes < 999_500 ? [bytes / 1000, "KB"] : [bytes / 1_000_000, "MB"];
    return `${value.toLocaleString(first.language, { maximumFractionDigits: unit === "MB" ? 2 : 0 })} ${unit}`;
  };
  /** Pixels, format and file size, one below the other. */
  const describe = (id, size, format, bytes) => {
    const lines = [size && `${size[0]} × ${size[1]}`, [format?.toUpperCase(), bytes].filter(Boolean).join(" · ")];
    $(id).replaceChildren(...lines.filter(Boolean).map(line => element("span", { textContent: line })));
  };

  function showSize() {
    const sides = !byPercent();
    const placed = sides && !locked();
    for (const [id, visible] of Object.entries({
      "sides-row": sides, "long-row": sides && locked(), "lock-row": sides, "percent-row": !sides,
      "shape-row": placed, "color-row": placed && pressed("shapes") === "color",
    })) $(id).hidden = !visible;
    const color = ownColor() && !found ? "" : $("shape-color").value;
    $("color-name").textContent = color;

    const size = target();
    const [w, h] = size ?? [source?.width ?? 1, source?.height ?? 1];
    const scale = Math.min(180 / w, 240 / h);
    const frame = $("size-frame");
    frame.style.width = `${Math.max(2, Math.round(w * scale))}px`;
    frame.style.height = `${Math.max(2, Math.round(h * scale))}px`;
    frame.dataset.fill = placed ? pressed("shapes") : "crop";
    frame.style.background = placed && pressed("shapes") === "color" ? color
      : placed && pressed("shapes") === "transparent" && $("size-format").value === "jpg" ? "#fff" : "";
    $("size-image").hidden = !picture;

    describe("size-before", source && [source.width, source.height], source?.type, source && bytesText(source.bytes));
    describe("size-after", size, $("size-format").value || source?.format, source && size ? "…" : "");
    const own = placed && pressed("shapes") === "color" && ownColor();
    $("size-note").textContent = files.count < 2 ? "" : own ? text("own-color-hint") : placed ? "" : text("others");
    scheduleTrial();
  }

  let timer = null;
  let trying = false;
  let again = false;
  function scheduleTrial() {
    clearTimeout(timer);
    if (section === "resize" && source) timer = setTimeout(tryOut, 300);
  }

  /** Let the engine make the file in memory and show how large it gets. One at a
      time, and only the newest values count. */
  async function tryOut() {
    if (trying) {
      again = true;
      return;
    }
    const { choice } = sizing();
    if (!choice) return;
    const key = () => JSON.stringify([files.version, sizing().choice]);
    const asked = key();
    trying = true;
    let made = null;
    let problem = "";
    try {
      made = await invoke("custom_trial", { choice });
    } catch (error) {
      problem = String(error);
    }
    trying = false;
    if (again || asked !== key()) {
      again = false;
      return scheduleTrial();
    }
    if (made) {
      describe("size-after", [made.width, made.height], made.format, bytesText(made.bytes));
      const same = ["width", "height", "bytes", "format"].every(part => made[part] === source[part]);
      if (same && files.count < 2) $("size-note").textContent = text("unchanged");
    } else {
      describe("size-after", target(), $("size-format").value || source.format, "");
      if (problem) $("size-note").textContent = problem;
    }
  }

  async function loadDetails() {
    const version = files.version;
    const next = await invoke("custom_details").catch(() => null);
    if (version !== files.version) return;
    source = next && { ...next, type: files.names[0].split(".").pop() };
    if (source && !$("size-width").value && !$("size-height").value) {
      $("size-width").value = source.width;
      $("size-height").value = source.height;
      if (section === "resize") $("size-width").select();
    }
    follow();
    if (ownColor()) showOwnColor();
    else showSize();
  }

  /** Show the general color of the first file. The engine gives every file its own. */
  async function showOwnColor() {
    const version = files.version;
    found = false;
    showSize();
    const color = await invoke("custom_color").catch(() => null);
    if (!color || version !== files.version || !ownColor()) return;
    $("shape-color").value = color;
    found = true;
    showSize();
  }

  function buildSize() {
    segments($("size-mode"), ["size", "percent"], name => `mode-${name}`, "size", showSize);
    segments($("shapes"), ["crop", "stretch", "color", "transparent"],
      name => name === "crop" ? "fill-crop" : `shape-${name}`, "crop", showSize);
    $("size-format").append(
      element("option", { value: "", textContent: text("format-same") }),
      ...["jpg", "png", "webp"].map(value => element("option", { value, textContent: value.toUpperCase() })));
    $("long-presets").append(...[3840, 1920, 1280, 800].map(size => {
      const button = element("button", { type: "button", className: "btn btn-secondary btn-sm", textContent: size });
      button.addEventListener("click", () => {
        side = source && source.height > source.width ? "height" : "width";
        $(`size-${side}`).value = size;
        $(`size-${side}`).removeAttribute("aria-invalid");
        follow();
        showSize();
      });
      return button;
    }));
    presets($("percent-presets"), $("size-percent"), ["25%", "50%", "75%", "200%"].map(value => [value, value]));
    for (const name of ["width", "height"]) {
      const input = $(`size-${name}`);
      input.addEventListener("focus", () => input.select());
      input.addEventListener("input", () => {
        side = name;
        input.removeAttribute("aria-invalid");
        follow();
        showSize();
      });
    }
    $("own-color").addEventListener("click", () => {
      $("own-color").setAttribute("aria-pressed", String(!ownColor()));
      if (ownColor()) showOwnColor();
      else showSize();
    });
    $("shape-color").addEventListener("input", () => $("own-color").setAttribute("aria-pressed", "false"));
    $("lock-ratio").addEventListener("change", () => { follow(); showSize(); });
    for (const id of ["size-percent", "shape-color", "size-limit-other"]) $(id).addEventListener("input", showSize);
    for (const id of ["size-format", "size-limit"]) $(id).addEventListener("change", showSize);
  }

  /** The chosen file size limit in KB, null without one, or the wrong field. */
  function limitOf(id) {
    if ($(id).value !== "other") return { kb: Number($(id).value) || null };
    const kb = parseSize($(`${id}-other`).value);
    return kb ? { kb } : { wrong: $(`${id}-other`) };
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
        input.dispatchEvent(new Event("input"));
      });
      return button;
    }));
    input.oninput = () => {
      input.removeAttribute("aria-invalid");
      mark();
    };
    mark();
  }

  /** Combining and merging: the files in the order of the PDF, their rows by
      number, whether the user has changed the order, and the version of the
      selection that it belongs to. */
  let order = [];
  let rows = new Map();
  let arranged = false;
  let dragged = null;
  let loaded = null;
  let asked = 0;
  const counted = (key, count) => text(key).replace(/\{\s*\$?count\s*\}/, count.toLocaleString(first.language));

  function showOrder() {
    const list = $("order");
    const focused = document.activeElement;
    // Rows that are in place stay untouched, or a drag would end.
    order.forEach((file, place) => {
      const row = rows.get(file.index);
      if (list.children[place] !== row) list.insertBefore(row, list.children[place] ?? null);
    });
    if (list.contains(focused)) focused.focus();
    showEnds();
    showTotal();
  }

  function showEnds() {
    const list = $("order");
    for (const button of list.querySelectorAll("[aria-disabled]")) button.removeAttribute("aria-disabled");
    // Not `disabled`, which would drop the focus of a button that was just used.
    list.firstElementChild?.querySelector(".order-move").setAttribute("aria-disabled", "true");
    list.lastElementChild?.querySelector(".order-move:last-child").setAttribute("aria-disabled", "true");
  }

  function showTotal() {
    const pages = order.reduce((sum, file) => sum + (file.pages ?? NaN), 0);
    $("order-total").textContent = [counted("order-files", order.length),
      pages && (pages === 1 ? text("order-page") : counted("order-pages", pages))].filter(Boolean).join(" · ");
  }

  /** Put a file at another place and keep the focus on the button that did it. */
  function place(file, to) {
    const from = order.indexOf(file);
    const target = Math.min(Math.max(to, 0), order.length - 1);
    if (from < 0 || target === from) return;
    const focused = document.activeElement;
    const row = rows.get(file.index);
    // Moving only this row keeps a drag alive.
    $("order").insertBefore(row, $("order").children[target > from ? target + 1 : target] ?? null);
    order.splice(from, 1);
    order.splice(target, 0, file);
    arranged = true;
    showEnds();
    if (row.contains(focused)) focused.focus();
    row.scrollIntoView({ block: "nearest" });
    $("order-said").textContent = `${file.name}: ${target + 1} / ${order.length}`;
  }

  function orderRow(file) {
    const move = (key, path, step) => {
      const button = element("button", { type: "button", className: "btn btn-ghost btn-sm order-move", title: text(key) });
      button.setAttribute("aria-label", `${text(key)}: ${file.name}`);
      button.innerHTML = `<svg viewBox="0 0 16 16" aria-hidden="true"><path d="${path}"/></svg>`;
      button.addEventListener("click", () => place(file, order.indexOf(file) + step));
      return button;
    };
    const image = element("img", { alt: "", draggable: false, hidden: true });
    const row = element("li", { className: "order-row", draggable: true },
      element("span", { className: "order-thumb" }, image),
      element("span", { className: "order-file", title: file.path },
        element("span", { className: "order-title", textContent: file.name }),
        element("small", { textContent: file.folder ?? "" })),
      element("small", { className: "order-count" }),
      move("order-up", "M8 13V3M4 7l4-4 4 4", -1),
      move("order-down", "M8 3v10M4 9l4 4 4-4", 1));
    row.addEventListener("keydown", event => {
      const to = { ArrowUp: order.indexOf(file) - 1, ArrowDown: order.indexOf(file) + 1, Home: 0, End: order.length }[event.key];
      if (to === undefined) return;
      event.preventDefault();
      place(file, to);
    });
    row.addEventListener("dragstart", event => {
      dragged = file;
      event.dataTransfer.effectAllowed = "move";
      event.dataTransfer.setData("text/plain", file.name);
      row.classList.add("dragged");
    });
    row.addEventListener("dragend", () => {
      dragged = null;
      row.classList.remove("dragged");
    });
    row.file = file;
    tell(file, row);
    seen.observe(row);
    return row;
  }

  const tell = (file, row) => {
    row.querySelector(".order-count").textContent = !file.pages ? ""
      : file.pages === 1 ? text("order-page") : counted("order-pages", file.pages);
  };

  // Reading many files at once would slow the others down, so they take turns,
  // and the rows on screen come first.
  const wanted = [];
  let reading = 0;
  function read() {
    while (reading < 2 && wanted.length) {
      const { row, job } = wanted.shift();
      if (rows.get(row.file.index) !== row) continue;
      reading += 1;
      job(row).catch(() => {}).finally(() => { reading -= 1; read(); });
    }
  }
  async function readThumb(row) {
    const bytes = await invoke("custom_thumb", { index: row.file.index });
    if (rows.get(row.file.index) !== row) return;
    const url = URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type: "image/png" }));
    const image = row.querySelector("img");
    image.onload = () => URL.revokeObjectURL(url);
    image.src = url;
    image.hidden = false;
  }
  async function readPages(row) {
    const pages = await invoke("custom_pages", { index: row.file.index });
    if (rows.get(row.file.index) !== row) return;
    row.file.pages = pages;
    tell(row.file, row);
    showTotal();
  }
  const seen = new IntersectionObserver(entries => {
    for (const { isIntersecting, target } of entries) {
      if (!isIntersecting) continue;
      seen.unobserve(target);
      wanted.unshift({ row: target, job: readThumb });
    }
    read();
  }, { rootMargin: "200px" });

  /** A new click in the menu brings other files. */
  function forgetOrder() {
    order = [];
    rows = new Map();
    wanted.length = 0;
    arranged = false;
    dragged = null;
    loaded = null;
    asked += 1;
    seen.disconnect();
    $("order").replaceChildren();
  }

  /** Files keep their number while the selection grows. */
  async function loadOrder() {
    const version = files.version;
    const turn = ++asked;
    loaded = null;
    const list = await invoke("custom_order").catch(() => null);
    if (!list || turn !== asked || version !== files.version) return;
    const known = new Map(order.map(file => [file.index, file]));
    const next = list.map(file => known.get(file.index) ?? file);
    for (const file of next) {
      if (rows.has(file.index)) continue;
      const row = orderRow(file);
      rows.set(file.index, row);
      if (file.pages === null) wanted.push({ row, job: readPages });
    }
    order = arranged ? [...order, ...next.filter(file => !known.has(file.index))] : next;
    loaded = version;
    showOrder();
    read();
  }

  $("order").addEventListener("dragover", event => {
    if (!dragged) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "move";
    const row = event.target.closest(".order-row");
    if (!row || row.file === dragged) return;
    // Change places once the pointer is past the middle, so rows do not flicker.
    const box = row.getBoundingClientRect();
    const [from, to] = [order.indexOf(dragged), order.indexOf(row.file)];
    const past = event.clientY > box.top + box.height / 2;
    if (from < to ? past : !past) place(dragged, to);
  });
  $("order").addEventListener("drop", event => { if (dragged) event.preventDefault(); });
  $("order-reverse").addEventListener("click", () => {
    order.reverse();
    arranged = true;
    showOrder();
  });
  $("order-name").addEventListener("click", () => {
    arranged = false;
    loadOrder();
  });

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
    if (name === "resize") showSize();
    if (PANELS[name] === "order" && loaded !== files.version) loadOrder();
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
    for (const id of ["limit", "size-limit"]) {
      const kept = $(id).value;
      $(id).replaceChildren(
        element("option", { value: "", textContent: text("limit-none") }),
        ...limits.map(([key, kb]) => element("option", { value: String(kb), textContent: `${text(key)} · ${sizeText(kb)}` })),
        element("option", { value: "other", textContent: text("other") }));
      if ([...$(id).options].some(option => option.value === kept)) $(id).value = kept;
      $(`${id}-other`).hidden = $(id).value !== "other";
    }
    if (!edited) $("fit").value = sizeText(files.videos ? first.video_target_kb : first.target_kb);
    presets($("fit-presets"), $("fit"), limits.map(([key, kb]) => [text(key), sizeText(kb)]));

    // A new click in the menu asks for a section and brings another picture.
    source = null;
    if (files.clicks !== clicks) {
      forgetOrder();
      clicks = files.clicks;
      section = files.section ?? section;
      side = "width";
      for (const id of ["size-width", "size-height"]) {
        $(id).value = "";
        $(id).removeAttribute("aria-invalid");
      }
    }
    open(files.sections.includes(section) ? section : files.sections[0]);
    showFrame();
    if (files.sections.includes("resize")) loadDetails();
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
    for (const id of ["frame-front", "frame-back", "size-image"]) {
      if (url) $(id).src = url;
      else $(id).removeAttribute("src");
    }
    $("size-image").hidden = !url;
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
        const limit = limitOf("limit");
        if (limit.wrong) return wrong(limit.wrong);
        remember("ratio", ratio()[0]);
        remember("fill", fill());
        return { action: "aspect", ratio: ratio()[0], fill: fill(), full: $("full").checked && !files.videos, limit_kb: limit.kb };
      }
      case "resize": {
        const result = sizing();
        return result.choice ?? wrong(result.wrong);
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
      case "combine":
      case "merge":
        if (loaded === files.version) return { action: `${section}-pdf` };
        // The list is still on its way.
        status(text("order-changed"));
        return null;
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
      const placed = PANELS[section] === "order" ? { version: files.version, files: order.map(file => file.index) } : null;
      await invoke("custom_start", { choice: chosen, order: placed });
    } catch (error) {
      $("start").disabled = false;
      if (error === "changed") return status(text("order-changed"));
      if (error !== "invalid") return status(`${text("failed")} ${error}`);
      const input = { aspect: "limit-other", resize: byPercent() ? "size-percent" : "size-width", pages: "pages", lock: "password", unlock: "password" }[section] ?? "fit";
      wrong($(input));
    }
  }

  document.documentElement.lang = first.language;
  document.title = text("title");
  for (const node of document.querySelectorAll("[data-text]")) node.textContent = text(node.dataset.text);
  for (const node of document.querySelectorAll("[data-label]")) node.setAttribute("aria-label", text(node.dataset.label));
  buildRatios();
  buildSize();
  $("pages").value = first.pages;

  $("form").addEventListener("submit", start);
  $("cancel").addEventListener("click", () => invoke("custom_close"));
  $("full").addEventListener("change", showFrame);
  for (const id of ["limit", "size-limit"]) {
    $(id).addEventListener("change", () => {
      $(`${id}-other`).hidden = $(id).value !== "other";
      if ($(id).value === "other") $(`${id}-other`).select();
    });
  }
  $("reveal").addEventListener("change", () => {
    for (const id of ["password", "again"]) $(id).type = $("reveal").checked ? "text" : "password";
  });
  for (const id of ["password", "again", "pages", "limit-other", "size-limit-other"]) {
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
