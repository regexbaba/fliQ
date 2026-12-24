(() => {
  "use strict";

  const BATCH_STATUS = new Set(["running", "completed", "interrupted"]);
  const ENTRY_STATUS = new Set(["completed", "failed", "cancelled", "interrupted", "skipped", "undone"]);
  const POLL_ACTIVE_MS = 1000;
  const POLL_IDLE_MS = 3000;

  function el(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
  }

  function entryKey(batchId, entryId) {
    return JSON.stringify([batchId, entryId]);
  }

  function formatStarted(ms) {
    if (!Number.isFinite(ms) || ms <= 0) return "";
    const date = new Date(ms);
    if (Number.isNaN(date.getTime())) return "";
    const locale = document.documentElement.lang || undefined;
    const now = new Date();
    const sameDay =
      date.getFullYear() === now.getFullYear() &&
      date.getMonth() === now.getMonth() &&
      date.getDate() === now.getDate();
    try {
      return new Intl.DateTimeFormat(
        locale,
        sameDay
          ? { hour: "2-digit", minute: "2-digit", second: "2-digit" }
          : { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" }
      ).format(date);
    } catch {
      return date.toLocaleTimeString();
    }
  }

  window.initActivity = function initActivity(panel, callBackend, t, initialBatches) {
    if (!panel || panel.dataset.activityInit === "1") return;
    panel.dataset.activityInit = "1";

    const tr = (suffix) => t("ui-activity-" + suffix);
    const progressText = (done, total) => {
      const label = tr("progress");
      return /\{\s*\$?(?:done|total)\s*\}/i.test(label)
        ? label.replace(/\{\s*\$?done\s*\}/gi, String(done)).replace(/\{\s*\$?total\s*\}/gi, String(total))
        : `${label}: ${done}/${total}`;
    };
    const truncatedText = (shown, done) => {
      const label = tr("truncated");
      return /\{\s*\$?(?:shown|done)\s*\}/i.test(label)
        ? label.replace(/\{\s*\$?shown\s*\}/gi, String(shown)).replace(/\{\s*\$?done\s*\}/gi, String(done))
        : `${shown}/${done} ${label}`;
    };

    panel.setAttribute("aria-labelledby", "activity-title");
    const header = el("div", "section-header activity-header");
    const titleGroup = el("div", "section-title-group");
    const heading = el("h2");
    heading.id = "activity-title";
    const hint = el("p", "section-hint");
    titleGroup.append(heading, hint);

    const toolbar = el("div", "activity-toolbar");
    const refreshBtn = el("button", "btn btn-subtle btn-sm");
    refreshBtn.type = "button";
    refreshBtn.id = "activity-refresh";
    const clearBtn = el("button", "btn btn-ghost btn-sm");
    clearBtn.type = "button";
    clearBtn.id = "activity-clear";
    toolbar.append(refreshBtn, clearBtn);
    header.append(titleGroup, toolbar);

    const body = el("div", "activity-body");
    const noticeEl = el("div", "activity-notice");
    noticeEl.setAttribute("role", "status");
    noticeEl.setAttribute("aria-live", "polite");
    noticeEl.hidden = true;
    const listEl = el("div", "activity-list");
    body.append(noticeEl, listEl);
    panel.replaceChildren(header, body);

    let batches = [];
    const openBatches = new Set();
    const seenBatches = new Set();
    const confirming = new Set();
    const inFlightUndo = new Set();
    const batchNodes = new Map();

    let notice = { suffix: "", tone: "idle", source: "" };
    let pollTimer = null;
    let loadSeq = 0;
    let loading = false;
    let manualRefresh = false;
    let clearing = false;
    let reconciling = false;
    let hasLoaded = false;
    let retrying = null;
    let confirmingAll = null;
    let undoingAll = false;

    function setNotice(suffix, tone, source) {
      notice = { suffix, tone, source };
      noticeEl.dataset.tone = tone;
      noticeEl.textContent = suffix ? tr(suffix) : "";
      noticeEl.hidden = !suffix;
    }

    function applyStaticText() {
      heading.textContent = tr("title");
      hint.textContent = tr("hint");
      refreshBtn.textContent = tr("refresh");
      clearBtn.textContent = tr("clear");
      noticeEl.textContent = notice.suffix ? tr(notice.suffix) : "";
      noticeEl.hidden = !notice.suffix;
    }

    function updateToolbar() {
      refreshBtn.disabled = manualRefresh || clearing;
      clearBtn.disabled = clearing || inFlightUndo.size > 0 || !batches.some((b) => b && b.status !== "running");
    }

    function createBatchNode(batchId) {
      const details = el("details", "activity-batch");
      details.dataset.batchId = batchId;

      const summary = el("summary", "activity-batch-summary");
      const top = el("div", "activity-batch-top");
      const chevron = el("span", "activity-chevron");
      chevron.setAttribute("aria-hidden", "true");
      const badge = el("span", "activity-badge");
      const time = el("time", "activity-time");
      const counts = el("div", "activity-counts");
      const failedChip = el("span", "activity-count");
      failedChip.dataset.tone = "failed";
      const cancelledChip = el("span", "activity-count");
      cancelledChip.dataset.tone = "skipped";
      const skippedChip = el("span", "activity-count");
      skippedChip.dataset.tone = "skipped";
      const warningChip = el("span", "activity-count");
      warningChip.dataset.tone = "warning";
      const fraction = el("span", "activity-fraction");
      counts.append(failedChip, cancelledChip, skippedChip, warningChip, fraction);
      top.append(chevron, badge, time, counts);

      const progress = el("progress", "activity-progress");
      summary.append(top, progress);
      const retry = el("button", "btn btn-subtle btn-sm activity-retry");
      retry.type = "button";
      retry.hidden = true;
      const undoAll = {};
      for (const [name, cls] of [["start", "activity-undo-all btn-subtle"], ["confirm", "activity-confirm-all"], ["cancel", "activity-cancel-all btn-ghost"]]) {
        const button = el("button", "btn btn-sm " + cls);
        button.type = "button";
        button.hidden = true;
        undoAll[name] = button;
      }
      const batchActions = el("div", "activity-batch-actions");
      batchActions.append(retry, undoAll.start, undoAll.confirm, undoAll.cancel);
      const truncatedEl = el("p", "activity-truncated");
      truncatedEl.hidden = true;
      const entriesList = el("ul", "activity-entries");
      details.append(summary, batchActions, truncatedEl, entriesList);

      details.addEventListener("toggle", () => {
        // Ignore queued events from initial expansion or a removed batch.
        if (reconciling || batchNodes.get(batchId)?.details !== details) return;
        if (details.open !== openBatches.has(batchId)) render();
      });

      return { details, badge, time, failedChip, cancelledChip, skippedChip, warningChip, fraction, progress, retry, undoAll, batchActions, truncatedEl, entriesList, entryNodes: new Map() };
    }

    function createEntryNode(entryId) {
      const li = el("li", "activity-entry");
      li.dataset.entryId = entryId;
      const main = el("div", "activity-entry-main");
      const name = el("button", "activity-name");
      name.type = "button";
      const detail = el("p", "activity-detail");
      const reason = el("span");
      const output = el("button", "activity-output");
      output.type = "button";
      const sizes = el("span", "activity-sizes");
      detail.append(reason, output, sizes);
      const warning = el("p", "activity-detail activity-warning");
      const help = el("button", "activity-help");
      help.type = "button";
      main.append(name, detail, warning, help);

      const side = el("div", "activity-entry-side");
      const badge = el("span", "activity-badge");
      const actions = el("div", "activity-entry-actions");
      side.append(badge, actions);
      li.append(main, side);
      return { li, name, detail, reason, output, sizes, warning, help, badge, actions, mode: "none", btns: {} };
    }

    // The same units as in notifications and in the size limits.
    function fileSize(bytes) {
      const [value, unit] = bytes <= 999000 ? [Math.ceil(bytes / 1000), "KB"]
        : bytes < 999950000 ? [bytes / 1e6, "MB"] : [bytes / 1e9, "GB"];
      const lang = document.documentElement.lang;
      return `${value.toLocaleString(lang, { maximumFractionDigits: 1, useGrouping: false })} ${unit}`;
    }

    function sizesText(sizes) {
      return Array.isArray(sizes) && sizes.length === 2 && sizes.every(Number.isFinite)
        ? sizes.map(fileSize).join(" → ") : "";
    }

    function setBtn(btn, suffix, fileName, busy, forceLabels) {
      if (!btn) return;
      if (forceLabels || btn.dataset.name !== fileName) {
        const label = tr(suffix);
        btn.textContent = label;
        btn.setAttribute("aria-label", `${label}: ${fileName}`);
        btn.dataset.name = fileName;
      }
      btn.disabled = busy;
    }

    function updateEntryActions(rec, entry, batchId, forceLabels) {
      const key = entryKey(batchId, rec.li.dataset.entryId);
      const status = ENTRY_STATUS.has(entry.status) ? entry.status : "error";
      const mode = !entry.canUndo || status === "undone" ? "none" : confirming.has(key) ? "confirm" : "undo";
      const busy = inFlightUndo.has(key) || clearing;
      const fileName = String(entry.name || "");

      if (rec.mode !== mode) {
        rec.mode = mode;
        rec.btns = {};
        if (mode === "none") {
          rec.actions.replaceChildren();
        } else if (mode === "undo") {
          const undo = el("button", "btn btn-subtle btn-sm activity-undo");
          undo.type = "button";
          rec.btns.undo = undo;
          rec.actions.replaceChildren(undo);
        } else {
          const group = el("span", "activity-confirm-group");
          group.setAttribute("role", "group");
          const confirm = el("button", "btn btn-sm activity-confirm");
          confirm.type = "button";
          const cancel = el("button", "btn btn-ghost btn-sm activity-cancel");
          cancel.type = "button";
          rec.btns = { confirm, cancel };
          group.append(confirm, cancel);
          rec.actions.replaceChildren(group);
        }
        forceLabels = true;
      }

      if (mode === "confirm") {
        rec.actions.firstElementChild.setAttribute("aria-label", `${tr("undo")}: ${fileName}`);
      }
      setBtn(rec.btns.undo, "undo", fileName, busy, forceLabels);
      setBtn(rec.btns.confirm, "confirm", fileName, busy, forceLabels);
      setBtn(rec.btns.cancel, "cancel", fileName, busy, forceLabels);
    }

    function render(forceLabels = false) {
      reconciling = true;
      try {
        for (const [id, rec] of batchNodes) {
          if (rec.details.open) openBatches.add(id);
          else openBatches.delete(id);
        }
        updateToolbar();

        const validBatches = batches.filter((b) => b && typeof b === "object");
        const activeBatchIds = new Set();
        const activeUndoKeys = new Set();
        for (const batch of validBatches) {
          const batchId = String(batch.id ?? "");
          activeBatchIds.add(batchId);
          if (!confirming.size || !openBatches.has(batchId)) continue;
          for (const entry of Array.isArray(batch.entries) ? batch.entries : []) {
            if (!entry || typeof entry !== "object") continue;
            const st = ENTRY_STATUS.has(entry.status) ? entry.status : "error";
            if (entry.canUndo && st !== "undone") activeUndoKeys.add(entryKey(batchId, String(entry.id ?? "")));
          }
        }
        for (const id of [...openBatches]) if (!activeBatchIds.has(id)) openBatches.delete(id);
        for (const id of [...seenBatches]) if (!activeBatchIds.has(id)) seenBatches.delete(id);
        for (const key of [...confirming]) if (!activeUndoKeys.has(key)) confirming.delete(key);

        if (validBatches.length === 0) {
          batchNodes.clear();
          const empty = listEl.firstElementChild?.classList.contains("activity-empty")
            ? listEl.firstElementChild
            : el("div", "empty-state activity-empty");
          empty.textContent = tr("empty");
          if (listEl.childElementCount !== 1 || listEl.firstElementChild !== empty) listEl.replaceChildren(empty);
          return;
        }

        listEl.querySelector(".activity-empty")?.remove();
        const seenPass = new Set();
        let batchIdx = 0;

        for (const batch of validBatches) {
          const batchId = String(batch.id ?? "");
          if (seenPass.has(batchId)) continue;
          seenPass.add(batchId);

          const status = BATCH_STATUS.has(batch.status) ? batch.status : "interrupted";
          const total = Math.max(0, Number(batch.total) || 0);
          const done = Math.max(0, Number(batch.done) || 0);
          const failed = Math.max(0, Number(batch.failed) || 0);
          const cancelled = Math.max(0, Number(batch.cancelled) || 0);
          const skipped = Math.max(0, Number(batch.skipped) || 0);

          let rec = batchNodes.get(batchId);
          if (!rec) {
            rec = createBatchNode(batchId);
            batchNodes.set(batchId, rec);
            if ((batchIdx === 0 || status === "running") && !seenBatches.has(batchId)) openBatches.add(batchId);
          }
          seenBatches.add(batchId);

          rec.details.dataset.status = status;
          rec.details.dataset.hasFailed = String(failed > 0);
          const wantOpen = openBatches.has(batchId);
          if (rec.details.open !== wantOpen) rec.details.open = wantOpen;

          rec.badge.dataset.status = status;
          rec.badge.textContent = tr(status);

          const started = Number(batch.started);
          const formatted = formatStarted(started);
          rec.time.textContent = formatted;
          rec.time.hidden = !formatted;
          if (formatted) {
            const dt = new Date(started);
            rec.time.dateTime = dt.toISOString();
            rec.time.title = dt.toLocaleString(document.documentElement.lang || undefined);
          }

          rec.failedChip.hidden = failed === 0;
          if (failed > 0) rec.failedChip.textContent = `${failed} ${tr("failed-count")}`;
          rec.cancelledChip.hidden = cancelled === 0;
          if (cancelled > 0) rec.cancelledChip.textContent = `${cancelled} ${tr("cancelled-count")}`;
          rec.skippedChip.hidden = skipped === 0;
          if (skipped > 0) rec.skippedChip.textContent = `${skipped} ${tr("skipped-count")}`;
          const warnings = [[batch.stills, "stills"], [batch.partial, "partials"]]
            .filter(([count]) => Number(count) > 0).map(([count, text]) => `${count} ${tr(text)}`);
          rec.warningChip.hidden = !warnings.length;
          rec.warningChip.textContent = warnings.join(" · ");

          const retryable = Math.max(0, Number(batch.retry) || 0);
          rec.retry.hidden = retryable === 0;
          rec.retry.disabled = retrying !== null || clearing;
          rec.retry.textContent = `${tr("retry")} (${retryable})`;

          const undoable = status === "running" ? 0 : undoableIds(batch).length;
          if (confirmingAll === batchId && undoable < 2) confirmingAll = null;
          const asking = confirmingAll === batchId;
          rec.undoAll.start.hidden = undoable < 2 || asking;
          rec.undoAll.confirm.hidden = rec.undoAll.cancel.hidden = !asking;
          rec.undoAll.start.textContent = `${tr("undo-all")} (${undoable})`;
          rec.undoAll.confirm.textContent = `${tr("confirm")} (${undoable})`;
          rec.undoAll.cancel.textContent = tr("cancel");
          for (const button of Object.values(rec.undoAll)) button.disabled = undoingAll || clearing;
          rec.batchActions.hidden = retryable === 0 && undoable < 2;

          const pLabel = progressText(done, total);
          rec.progress.hidden = status !== "running";
          rec.fraction.textContent = `${done}/${total}`;
          rec.fraction.title = pLabel;
          rec.progress.setAttribute("aria-label", pLabel);
          if (status === "running" && total === 0) {
            rec.progress.max = 1;
            rec.progress.removeAttribute("value");
          } else {
            rec.progress.max = Math.max(1, total);
            rec.progress.value = Math.min(done, rec.progress.max);
          }

          const shown = typeof batch.shown === "number" && Number.isFinite(batch.shown)
            ? Math.max(0, batch.shown)
            : (Array.isArray(batch.entries) ? batch.entries.length : done);
          const isTruncated = wantOpen && done > 0 && shown < done;
          rec.truncatedEl.hidden = !isTruncated;
          rec.truncatedEl.textContent = isTruncated ? truncatedText(shown, done) : "";

          // Closed batches need only their summary. Rebuild rows from the latest poll on expansion.
          const entries = wantOpen && Array.isArray(batch.entries) ? batch.entries : [];
          rec.entriesList.hidden = entries.length === 0;
          const seenEntries = new Set();
          let entryIdx = 0;
          for (const entry of entries) {
            if (!entry || typeof entry !== "object") continue;
            const entryId = String(entry.id ?? "");
            if (seenEntries.has(entryId)) continue;
            seenEntries.add(entryId);

            const eStatus = ENTRY_STATUS.has(entry.status) ? entry.status : "error";
            let eRec = rec.entryNodes.get(entryId);
            if (!eRec) {
              eRec = createEntryNode(entryId);
              rec.entryNodes.set(entryId, eRec);
            }

            eRec.li.dataset.status = eStatus;
            const fileName = String(entry.name || "");
            eRec.name.textContent = fileName;
            eRec.name.disabled = !entry.canShow;
            eRec.name.title = entry.canShow ? tr("show") : fileName;

            const reason = entry.messages?.[document.documentElement.lang] ?? entry.detail;
            const detailText = typeof reason === "string" ? reason.trim() : "";
            const isOutput = Boolean(entry.canShowOutput);
            eRec.reason.textContent = isOutput ? "" : detailText;
            eRec.output.textContent = isOutput ? detailText : "";
            eRec.output.title = isOutput ? tr("show") : "";
            eRec.output.hidden = !isOutput;
            eRec.sizes.textContent = isOutput ? sizesText(entry.sizes) : "";
            eRec.detail.hidden = !detailText;

            const warnings = [["stills", "still"], ["partial", "partial"]]
              .filter(([count]) => Number(entry[count]) > 0).map(([, text]) => tr(text));
            eRec.warning.hidden = !warnings.length;
            eRec.warning.textContent = warnings.join(" ");

            const code = /^FQ-\d{3}$/.test(entry.code) ? entry.code : "";
            eRec.help.hidden = !code;
            eRec.help.dataset.code = code;
            eRec.help.textContent = code ? `${code} · ${tr("help")}` : "";

            eRec.badge.dataset.status = eStatus;
            eRec.badge.textContent = tr(eStatus);
            updateEntryActions(eRec, entry, batchId, forceLabels);

            if (rec.entriesList.children[entryIdx] !== eRec.li) {
              rec.entriesList.insertBefore(eRec.li, rec.entriesList.children[entryIdx] || null);
            }
            entryIdx += 1;
          }

          for (const [id, eRec] of [...rec.entryNodes]) {
            if (!seenEntries.has(id)) {
              eRec.li.remove();
              rec.entryNodes.delete(id);
            }
          }

          if (listEl.children[batchIdx] !== rec.details) {
            listEl.insertBefore(rec.details, listEl.children[batchIdx] || null);
          }
          batchIdx += 1;
        }

        for (const [id, rec] of [...batchNodes]) {
          if (!seenPass.has(id)) {
            rec.details.remove();
            batchNodes.delete(id);
          }
        }
      } finally {
        reconciling = false;
      }
    }

    // Visibility-gated polling
    function isShownInDom() {
      if (!panel.isConnected || panel.hidden || panel.closest("[hidden]")) return false;
      const style = window.getComputedStyle ? window.getComputedStyle(panel) : null;
      return !style || (style.display !== "none" && style.visibility !== "hidden");
    }

    function isInViewport() {
      if (!isShownInDom()) return false;
      if (typeof panel.getBoundingClientRect !== "function") return true;
      const r = panel.getBoundingClientRect();
      if (r.width === 0 && r.height === 0) return false;
      const vh = window.innerHeight || document.documentElement.clientHeight || 0;
      const vw = window.innerWidth || document.documentElement.clientWidth || 0;
      return r.bottom > 0 && r.top < vh && r.right > 0 && r.left < vw;
    }

    let intersecting = typeof IntersectionObserver !== "function" ? true : isInViewport();
    const isVisible = () => document.visibilityState !== "hidden" && isShownInDom() && intersecting;

    function stopPolling() {
      if (pollTimer !== null) {
        clearTimeout(pollTimer);
        pollTimer = null;
      }
    }

    function schedulePoll() {
      stopPolling();
      if (!isVisible()) return;
      const active = batches.some((b) => b && b.status === "running");
      pollTimer = setTimeout(() => {
        pollTimer = null;
        if (isVisible()) load(false);
      }, active ? POLL_ACTIVE_MS : POLL_IDLE_MS);
    }

    async function load(isManual, force = false) {
      if (!isManual && !force && (clearing || inFlightUndo.size > 0)) {
        schedulePoll();
        return;
      }
      const seq = ++loadSeq;
      loading = true;
      if (isManual) {
        manualRefresh = true;
        updateToolbar();
      }
      stopPolling();

      try {
        const result = await callBackend("activity_list");
        if (seq !== loadSeq) return;
        batches = Array.isArray(result) ? result : [];
        hasLoaded = true;
        if (notice.source === "load") setNotice("", "idle", "");
        render(false);
      } catch {
        if (seq !== loadSeq) return;
        hasLoaded = true;
        setNotice("error", "error", "load");
        render(false);
      } finally {
        if (seq === loadSeq) {
          loading = false;
          manualRefresh = false;
          updateToolbar();
          schedulePoll();
        }
      }
    }

    function refocus(node) {
      if (document.activeElement === document.body) node?.focus();
    }

    async function performUndo(batchId, entryId) {
      const key = entryKey(batchId, entryId);
      if (inFlightUndo.has(key) || clearing) return;
      inFlightUndo.add(key);
      render(false);
      stopPolling();
      try {
        await callBackend("activity_undo", { batchId, entryId });
        confirming.delete(key);
        setNotice("undone", "success", "action");
      } catch {
        confirming.delete(key);
        setNotice("changed", "error", "action");
      } finally {
        inFlightUndo.delete(key);
        await load(false, true);
        // The confirmation is gone. Stay on the same file or its batch.
        const rec = batchNodes.get(batchId);
        const undo = rec?.entryNodes.get(entryId)?.btns.undo;
        refocus(undo ?? rec?.details.querySelector("summary"));
      }
    }

    function undoableIds(batch) {
      return (Array.isArray(batch?.entries) ? batch.entries : [])
        .filter((entry) => entry?.canUndo && entry.status !== "undone").map((entry) => String(entry.id ?? ""));
    }

    function cancelAll(details) {
      confirmingAll = null;
      render(false);
      details.querySelector(".activity-undo-all").focus();
    }

    async function performUndoAll(batchId) {
      if (undoingAll || clearing) return;
      undoingAll = true;
      const ids = undoableIds(batches.find((batch) => String(batch?.id ?? "") === batchId));
      const keys = ids.map((id) => entryKey(batchId, id)).filter((key) => !inFlightUndo.has(key));
      keys.forEach((key) => inFlightUndo.add(key));
      render(false);
      stopPolling();
      let failed = 0;
      for (const entryId of ids) {
        try {
          await callBackend("activity_undo", { batchId, entryId });
        } catch {
          failed += 1;
        }
      }
      keys.forEach((key) => inFlightUndo.delete(key));
      undoingAll = false;
      confirmingAll = null;
      setNotice(failed ? "changed" : "undone", failed ? "error" : "success", "action");
      await load(false, true);
      refocus(batchNodes.get(batchId)?.details.querySelector("summary"));
    }

    async function retryFailed(batchId) {
      if (retrying || clearing) return;
      retrying = batchId;
      render(false);
      try {
        await callBackend("activity_retry", { batchId });
        setNotice("retry-started", "success", "action");
        // The button disappears, so keep the keyboard in the same batch.
        batchNodes.get(batchId)?.details.querySelector("summary")?.focus();
      } catch {
        setNotice("retry-failed", "error", "action");
      } finally {
        retrying = null;
        await load(false, true);
        const rec = batchNodes.get(batchId);
        refocus(rec?.retry.hidden ? rec?.details.querySelector("summary") : rec?.retry);
      }
    }

    async function openHelp(code) {
      try {
        await callBackend("error_page", { language: document.documentElement.lang || "en", code });
        if (notice.source === "action") setNotice("", "idle", "");
      } catch {
        setNotice("help-failed", "error", "action");
      }
    }

    async function showFile(batchId, entryId, output) {
      try {
        await callBackend("activity_show", { batchId, entryId, output });
        if (notice.source === "action") setNotice("", "idle", "");
      } catch {
        setNotice("missing", "error", "action");
      }
    }

    async function clearFinished() {
      if (clearing || inFlightUndo.size > 0) return;
      clearing = true;
      updateToolbar();
      stopPolling();
      try {
        await callBackend("activity_clear");
        setNotice("", "idle", "");
      } catch {
        setNotice("error", "error", "action");
      } finally {
        clearing = false;
        await load(false, true);
        refocus(clearBtn.disabled ? refreshBtn : clearBtn);
      }
    }

    refreshBtn.addEventListener("click", async () => {
      if (notice.source === "action") setNotice("", "idle", "");
      await load(true);
      refocus(refreshBtn);
    });

    clearBtn.addEventListener("click", clearFinished);

    listEl.addEventListener("click", (event) => {
      const btn = event.target.closest("button");
      if (!btn || btn.disabled) return;
      if (btn.classList.contains("activity-help")) {
        openHelp(btn.dataset.code);
        return;
      }
      if (btn.classList.contains("activity-retry")) {
        retryFailed(btn.closest(".activity-batch").dataset.batchId);
        return;
      }
      const li = btn.closest(".activity-entry");
      const details = btn.closest(".activity-batch");
      if (!details) return;
      const batchId = details.dataset.batchId;
      if (btn.classList.contains("activity-undo-all")) {
        confirmingAll = batchId;
        render(false);
        details.querySelector(".activity-confirm-all").focus();
        return;
      }
      if (btn.classList.contains("activity-cancel-all")) {
        cancelAll(details);
        return;
      }
      if (btn.classList.contains("activity-confirm-all")) {
        performUndoAll(batchId);
        return;
      }
      if (!li) return;
      const entryId = li.dataset.entryId;
      if (btn.classList.contains("activity-name") || btn.classList.contains("activity-output")) {
        showFile(batchId, entryId, btn.classList.contains("activity-output"));
        return;
      }
      const key = entryKey(batchId, entryId);

      if (btn.classList.contains("activity-undo")) {
        confirming.add(key);
        render(false);
        li.querySelector(".activity-confirm")?.focus();
      } else if (btn.classList.contains("activity-cancel")) {
        confirming.delete(key);
        render(false);
        li.querySelector(".activity-undo")?.focus();
      } else if (btn.classList.contains("activity-confirm")) {
        performUndo(batchId, entryId);
      }
    });

    listEl.addEventListener("keydown", (event) => {
      if (event.key !== "Escape") return;
      if (event.target.matches(".activity-confirm-all, .activity-cancel-all")) {
        event.preventDefault();
        cancelAll(event.target.closest(".activity-batch"));
        return;
      }
      const group = event.target.closest(".activity-confirm-group");
      if (!group) return;
      const li = group.closest(".activity-entry");
      const details = group.closest(".activity-batch");
      if (!li || !details) return;
      event.preventDefault();
      confirming.delete(entryKey(details.dataset.batchId, li.dataset.entryId));
      render(false);
      li.querySelector(".activity-undo")?.focus();
    });

    panel.addEventListener("activity-language", () => {
      applyStaticText();
      render(true);
    });

    panel.addEventListener("activity-visibility", () => {
      syncVisibility(true);
    });

    function syncVisibility(immediate) {
      if (document.visibilityState !== "hidden" && isShownInDom()) {
        if (!intersecting && (typeof IntersectionObserver !== "function" || isInViewport())) {
          intersecting = true;
        }
        if (isVisible() && !loading && (immediate || pollTimer === null)) load(false);
      } else {
        intersecting = false;
        stopPolling();
      }
    }

    document.addEventListener("visibilitychange", () => syncVisibility(true));

    if (typeof IntersectionObserver === "function") {
      const io = new IntersectionObserver((entries) => {
        if (!panel.isConnected) {
          io.disconnect();
          stopPolling();
          return;
        }
        const next = Boolean(entries[entries.length - 1]?.isIntersecting);
        if (next === intersecting && hasLoaded) {
          if (!next) stopPolling();
          return;
        }
        intersecting = next;
        if (isVisible()) {
          if (!loading) load(false);
        } else {
          stopPolling();
        }
      }, { threshold: 0 });
      io.observe(panel);
    }

    if (typeof MutationObserver === "function") {
      const mo = new MutationObserver(() => {
        if (!panel.isConnected) {
          mo.disconnect();
          stopPolling();
          return;
        }
        syncVisibility(false);
      });
      mo.observe(panel, { attributes: true, attributeFilter: ["hidden", "style", "class"] });
    }

    applyStaticText();
    if (Array.isArray(initialBatches)) {
      batches = initialBatches;
      hasLoaded = true;
      render(true);
      if (isVisible()) schedulePoll();
    } else {
      render(true);
      if (isVisible()) load(false);
    }
  };
})();
