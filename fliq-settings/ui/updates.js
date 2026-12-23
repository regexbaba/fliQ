(() => {
  "use strict";

  const el = (tag, cls, props, ...kids) => {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    for (const [k, v] of Object.entries(props || {}))
      k.startsWith("aria-") || k === "role" ? node.setAttribute(k, v) : (node[k] = v);
    if (kids.length) node.append(...kids);
    return node;
  };
  const btn = (cls, id) => el("button", cls, { id, type: "button" });
  const setVer = (textEl, badgeEl, label, ver) => {
    const hasSlot = Boolean(ver && /\{\s*\$?version\s*\}/i.test(label));
    textEl.textContent = hasSlot ? label.replace(/\{\s*\$?version\s*\}/gi, ver) : label;
    badgeEl.textContent = hasSlot ? "" : ver;
    badgeEl.hidden = !badgeEl.textContent;
  };

  window.initUpdates = function initUpdates(panel, callBackend, t) {
    if (!panel || panel.dataset.updatesInit === "1") return;
    panel.dataset.updatesInit = "1";

    const tr = (suffix) => t("ui-update-" + suffix);
    const state = { current: "", automatic: false, canInstall: false, due: false };
    let available = "", status = "", busy = true, confirming = false, pendingAuto = null;

    panel.setAttribute("aria-labelledby", "updates-title");
    const heading = el("h2", "", { id: "updates-title" });
    const currentLabel = el("span", "updates-current-label");
    const currentVer = el("span", "updates-version");
    const meta = el("div", "updates-meta", null, currentLabel, currentVer);
    const autoLabel = el("label", "", { htmlFor: "update-auto" });
    const hintEl = el("p", "field-hint", { id: "updates-hint" });
    const autoInput = el("input", "", { id: "update-auto", type: "checkbox", "aria-describedby": "updates-hint" });
    const statusText = el("span", "updates-status-text");
    const nextVer = el("span", "updates-version updates-next-version");
    const statusBanner = el("div", "updates-status", null, statusText, nextVer);
    const manualEl = el("p", "field-hint updates-manual");
    const checkBtn = btn("btn btn-subtle btn-sm", "update-check");
    const installBtn = btn("btn btn-primary btn-sm", "update-install");
    const confirmBtn = btn("btn btn-primary btn-sm", "update-confirm");
    const cancelBtn = btn("btn btn-ghost btn-sm", "update-cancel");
    const confirmGroup = el("span", "updates-confirm-group", { role: "group" }, confirmBtn, cancelBtn);
    const releaseBtn = btn("btn btn-ghost btn-sm", "update-release");

    panel.replaceChildren(
      el("div", "section-header updates-header", null, el("div", "section-title-group", null, heading), meta),
      el("div", "setting-rows", null,
        el("div", "setting-row toggle-row", null,
          el("div", "toggle-copy", null, autoLabel, hintEl),
          el("label", "switch", null, autoInput, el("span", "switch-track", { "aria-hidden": "true" }))
        ),
        el("div", "setting-row updates-footer", null,
          el("div", "updates-status-wrap", { role: "status", "aria-live": "polite" }, statusBanner, manualEl),
          el("div", "updates-actions", null, checkBtn, installBtn, confirmGroup, releaseBtn)
        )
      )
    );

    const controls = [autoInput, checkBtn, installBtn, confirmBtn, cancelBtn, releaseBtn];
    const labels = [
      [heading, "title"], [autoLabel, "auto"], [hintEl, "hint"], [checkBtn, "check"],
      [installBtn, "install"], [confirmBtn, "confirm"], [cancelBtn, "cancel"], [releaseBtn, "release"]
    ];
    const applyState = (data) => {
      if (!data || typeof data !== "object") return;
      state.current = typeof data.current === "string" ? data.current.trim() : "";
      state.automatic = Boolean(data.automatic);
      state.canInstall = Boolean(data.canInstall);
      state.due = Boolean(data.due);
    };
    const render = () => {
      for (const [node, key] of labels) node.textContent = tr(key);
      setVer(currentLabel, currentVer, tr("current"), state.current);
      meta.hidden = !state.current;
      autoInput.checked = pendingAuto ?? state.automatic;
      confirmGroup.setAttribute("aria-label", tr("install"));

      const canOffer = Boolean(available && state.canInstall && status !== "launched");
      if (!canOffer) confirming = false;
      const showConfirm = canOffer && confirming;
      installBtn.hidden = !canOffer || confirming;
      confirmGroup.hidden = confirmBtn.hidden = cancelBtn.hidden = !showConfirm;
      const showManual = Boolean(available && !state.canInstall);
      manualEl.textContent = showManual ? tr("manual") : "";
      manualEl.hidden = !showManual;

      statusBanner.hidden = !status;
      statusBanner.dataset.tone = status === "error" ? "error"
        : status === "latest" || status === "launched" ? "success"
        : status === "available" ? "available" : "working";
      setVer(statusText, nextVer, status ? tr(status) : "", status === "available" ? available : "");
      document.querySelector('a[href="#tools"], a[href="#updates"]')?.classList.toggle("update-ready", !!available && status !== "launched");
      for (const c of controls) c.disabled = busy;
    };
    const runBusy = async (work) => {
      if (busy) return;
      const active = panel.contains(document.activeElement) ? document.activeElement : null;
      busy = true; render();
      try { await work(); }
      catch { status = "error"; }
      finally {
        busy = false; render();
        if (active && document.activeElement === document.body && !panel.closest("[hidden]")) {
          (active.hidden || active.disabled ? checkBtn : active).focus();
        }
      }
    };
    const doCheck = async (automatic = false) => {
      confirming = false; available = ""; status = "checking"; render();
      const res = await callBackend("update_check", { automatic });
      available = typeof res === "string" ? res.trim() : "";
      // Whether this copy can install it is only checked once there is an update.
      if (available) applyState(await callBackend("update_state"));
      status = available ? "available" : "latest";
    };

    autoInput.addEventListener("change", () => {
      if (busy) { autoInput.checked = state.automatic; return; }
      pendingAuto = autoInput.checked;
      runBusy(async () => {
        try { applyState(await callBackend("update_auto", { enabled: pendingAuto })); if (status === "error") status = ""; }
        finally { pendingAuto = null; }
        if (state.automatic && state.due) await doCheck(true);
      });
    });
    checkBtn.addEventListener("click", () => runBusy(doCheck));
    installBtn.addEventListener("click", () => {
      if (busy || !available || !state.canInstall) return;
      confirming = true; render(); confirmBtn.focus();
    });
    const cancelConfirm = () => {
      if (busy || !confirming) return;
      confirming = false; render(); installBtn.focus();
    };
    cancelBtn.addEventListener("click", cancelConfirm);
    confirmGroup.addEventListener("keydown", (e) => { if (e.key === "Escape") { e.preventDefault(); cancelConfirm(); } });
    confirmBtn.addEventListener("click", () => {
      if (busy || !confirming || !available || !state.canInstall) return;
      runBusy(async () => {
        confirming = false; status = "installing"; render();
        await callBackend("update_install", { version: available });
        status = "launched";
      });
    });
    releaseBtn.addEventListener("click", () => runBusy(() => callBackend("update_release")));
    panel.addEventListener("updates-language", render);
    render();
    (async () => {
      try {
        const initial = await callBackend("update_state");
        applyState(initial);
        if (initial.available) {
          available = initial.available;
          status = "available";
        }
        if (state.due && state.automatic) await doCheck(true);
      }
      catch { status = "error"; }
      finally { busy = false; render(); }
    })();
  };
})();
