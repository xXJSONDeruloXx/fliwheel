"use strict";
// The iPod interface: menus drawn inside the device's screen and driven by the click
// wheel, modelled on the iPod nano (3rd generation) firmware's own menus and wording
// (its Games menu counts plays, Settings ends in "Reset Settings" with "Reset All
// Settings" / "Cancel"). The page supplies what the menus act on through `host`.
//
// A screen is { title, items: () => [item], art?: (item) => url, onShow? }.
// An item is { label, value?: () => string, go?: () => screen, act?: () => void,
//   alt?: () => void (the Next button), adjust?: (dir) => void (Previous/Next),
//   choices?: { get, set, list: [[value, label]] }, info?: true, locked?: true }.

(function () {
  const CSS = `
  #ipodui { position: absolute; inset: 0; display: none; flex-direction: column; background: #fff; z-index: 3;
    font-family: "Myriad Pro", "Myriad Set Pro", "Helvetica Neue", Helvetica, Arial, sans-serif; color: #111;
    -webkit-user-select: none; user-select: none; overflow: hidden; }
  #ipodui.on { display: flex; }
  #ipodui .ip-bar { flex: 0 0 9.6cqw; display: flex; align-items: center; justify-content: center; position: relative;
    background: linear-gradient(#fdfdfd, #dfe3e7 55%, #c9ced4); border-bottom: 1px solid #8e959c; }
  #ipodui .ip-title { font-weight: 700; font-size: 4.4cqw; letter-spacing: .01em; max-width: 70%;
    overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  #ipodui .ip-play { position: absolute; left: 3%; width: 3.2cqw; height: 3.2cqw; }
  #ipodui .ip-play svg { width: 100%; height: 100%; fill: #3a6fb6; }
  #ipodui .ip-batt { position: absolute; right: 3%; width: 7.2cqw; height: 3.6cqw; border: .3cqw solid #555; border-radius: .6cqw;
    box-sizing: border-box; padding: .3cqw; }
  #ipodui .ip-batt::after { content: ""; position: absolute; right: -1.1cqw; top: 25%; height: 50%; width: .8cqw; background: #555;
    border-radius: 0 .3cqw .3cqw 0; }
  #ipodui .ip-batt i { display: block; height: 100%; background: linear-gradient(#a8ec7a, #4cb317); border-radius: .2cqw; }
  #ipodui .ip-batt.low i { background: linear-gradient(#ff9b8f, #d8231a); }
  #ipodui .ip-body { flex: 1; display: flex; min-height: 0; position: relative; }
  #ipodui .ip-stage { flex: 1; position: relative; overflow: hidden; min-width: 0; }
  #ipodui .ip-pane { position: absolute; inset: 0; background: #fff; }
  #ipodui .ip-pane.anim { transition: transform .22s ease-out; }
  #ipodui .ip-rows { position: absolute; left: 0; right: 0; top: 0; }
  #ipodui .ip-row { height: 8.8cqw; display: flex; align-items: center; padding: 0 2.4cqw 0 3.2cqw; font-size: 4.3cqw; font-weight: 600;
    white-space: nowrap; border-bottom: 1px solid transparent; }
  #ipodui .ip-row .l { flex: 1; overflow: hidden; text-overflow: ellipsis; }
  #ipodui .ip-row .v { flex: 0 1 auto; color: #6b7179; font-weight: 500; margin-left: 2cqw; overflow: hidden; text-overflow: ellipsis; max-width: 55%; }
  #ipodui .ip-row .c { flex: 0 0 auto; color: #7c838b; margin-left: 1.6cqw; font-weight: 700; }
  #ipodui .ip-row .k { flex: 0 0 auto; margin-left: 1.6cqw; width: 3cqw; height: 3cqw; fill: #7c838b; }
  #ipodui .ip-row.info { color: #333; font-weight: 500; }
  #ipodui .ip-row.info .v { color: #111; }
  #ipodui .ip-row.sel { background: linear-gradient(#7fb2ef, #3d7fde 50%, #2667cf); color: #fff; }
  #ipodui .ip-row.sel .v, #ipodui .ip-row.sel .c { color: #fff; }
  #ipodui .ip-row.sel .k { fill: #fff; }
  #ipodui .ip-row.dim .l { color: #8a9098; }
  #ipodui .ip-row.sel.dim .l { color: #dce8fb; }
  #ipodui .ip-scroll { position: absolute; right: 0; top: 0; bottom: 0; width: 2.2cqw; background: linear-gradient(90deg, #e6e9ec, #fafbfc);
    border-left: 1px solid #b7bdc4; display: none; }
  #ipodui .ip-scroll i { position: absolute; left: 15%; right: 15%; border-radius: 1cqw; background: linear-gradient(90deg, #4f7fbe, #2a5ea9); }
  #ipodui .ip-pane.scrolls .ip-rows { right: 2.2cqw; }
  #ipodui .ip-pane.scrolls .ip-scroll { display: block; }
  #ipodui .ip-msg { position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center;
    text-align: center; padding: 6cqw; font-size: 4.4cqw; font-weight: 600; gap: 2.4cqw; color: #222; }
  #ipodui .ip-msg small { font-size: 3.4cqw; font-weight: 500; color: #555; }
  #ipodui .ip-side { flex: 0 0 47%; position: relative; background: #000; border-left: 1px solid #6d737a; overflow: hidden; display: none; }
  #ipodui.split .ip-side { display: block; }
  #ipodui .ip-side img { position: absolute; left: 8%; right: 8%; top: 7%; width: 84%; aspect-ratio: 1; object-fit: cover;
    border-radius: 1cqw; box-shadow: 0 1cqw 3cqw rgba(0,0,0,.6); }
  #ipodui .ip-side .refl { top: auto; bottom: -45%; transform: scaleY(-1); opacity: .28;
    -webkit-mask-image: linear-gradient(transparent 55%, #000); mask-image: linear-gradient(transparent 55%, #000); }
  #ipodui .ip-side .cap { position: absolute; left: 4%; right: 4%; bottom: 4%; color: #e9ecef; font-size: 3.3cqw; font-weight: 600;
    text-align: center; text-shadow: 0 1px 2px #000; line-height: 1.25; }
  #ipodui .ip-side .cap small { display: block; color: #aab3bd; font-weight: 500; font-size: 3cqw; }
  #ipodui .ip-side .logo { position: absolute; inset: 0; display: flex; align-items: center; justify-content: center;
    background: radial-gradient(circle at 50% 40%, #39424d, #0c0e11 70%); color: #fff; font-size: 7cqw; font-weight: 700; letter-spacing: -.02em; }
  `;

  const PLAY_SVG = '<svg viewBox="0 0 10 10"><path d="M1 0l9 5-9 5z"/></svg>';
  const LOCK_SVG = '<svg class="k" viewBox="0 0 10 12"><path d="M2 5V3.5a3 3 0 016 0V5h1v7H1V5zm1.5 0h3V3.5a1.5 1.5 0 00-3 0z"/></svg>';

  window.IpodUI = function (host) {
    const style = document.createElement("style");
    style.textContent = CSS;
    document.head.appendChild(style);
    const root = document.createElement("div");
    root.id = "ipodui";
    root.innerHTML = `<div class="ip-bar"><span class="ip-play">${PLAY_SVG}</span><span class="ip-title"></span>
      <span class="ip-batt"><i></i></span></div>
      <div class="ip-body"><div class="ip-stage"></div><div class="ip-side"></div></div>`;
    host.screen.appendChild(root);
    const titleEl = root.querySelector(".ip-title"), stage = root.querySelector(".ip-stage"), side = root.querySelector(".ip-side");
    const batt = root.querySelector(".ip-batt");

    // The device's own battery where the browser says (phones), else full.
    if (navigator.getBattery) {
      navigator.getBattery().then((b) => {
        const show = () => { batt.querySelector("i").style.width = Math.max(8, b.level * 100) + "%"; batt.classList.toggle("low", b.level < 0.2); };
        show(); b.addEventListener("levelchange", show);
      }).catch(() => {});
    }

    const stack = []; // { screen, sel, top, items, pane }

    function rowHtml(it) {
      const v = it.value ? `<span class="v"></span>` : "";
      const tail = it.locked ? LOCK_SVG : it.go ? '<b class="c">›</b>' : "";
      return `<div class="ip-row${it.info ? " info" : ""}${it.dim ? " dim" : ""}"><span class="l"></span>${v}${tail}</div>`;
    }

    function build(entry) {
      const pane = document.createElement("div");
      pane.className = "ip-pane";
      entry.items = entry.screen.items();
      // A setting with options shows the one chosen.
      for (const it of entry.items) {
        if (it.choices && !it.value) {
          const c = it.choices;
          it.value = () => { const f = c.list.find(([v]) => String(v) === String(c.get())); return f ? f[1] : ""; };
        }
      }
      if (entry.screen.message) {
        pane.innerHTML = `<div class="ip-msg"></div>`;
        const m = entry.screen.message();
        pane.firstChild.innerHTML = `<div></div>${m.small ? "<small></small>" : ""}`;
        pane.firstChild.firstChild.textContent = m.text;
        if (m.small) pane.firstChild.lastChild.textContent = m.small;
      } else {
        pane.innerHTML = `<div class="ip-rows"></div><div class="ip-scroll"><i></i></div>`;
        const rows = pane.firstChild;
        rows.innerHTML = entry.items.map(rowHtml).join("");
        entry.items.forEach((it, i) => {
          const r = rows.children[i];
          r.querySelector(".l").textContent = it.label;
          r.addEventListener("click", () => { if (entry.sel === i) activate(); else { entry.sel = i; paint(); } });
        });
      }
      entry.pane = pane;
      return pane;
    }

    function fillValues(entry) {
      if (!entry.pane || entry.screen.message) return;
      const rows = entry.pane.firstChild.children;
      entry.items.forEach((it, i) => {
        if (!it.value) return;
        const v = rows[i] && rows[i].querySelector(".v");
        if (v) v.textContent = it.value();
      });
    }

    function selectable(entry, i) {
      const it = entry.items[i];
      return it && !it.info;
    }

    function paint() {
      const e = stack[stack.length - 1];
      if (!e) return;
      titleEl.textContent = typeof e.screen.title === "function" ? e.screen.title() : e.screen.title;
      if (e.screen.message) { setSide(e); return; }
      const rows = e.pane.firstChild, scroll = e.pane.lastChild;
      for (let i = 0; i < rows.children.length; i++) rows.children[i].classList.toggle("sel", i === e.sel);
      const rowH = rows.children[0] ? rows.children[0].offsetHeight : 0;
      // Hidden (a game is showing): nothing to measure; paint again when shown.
      if (!rowH || !e.pane.clientHeight) { setSide(e); return; }
      if (!Number.isFinite(e.top)) e.top = 0;
      const fits = Math.max(1, Math.floor(e.pane.clientHeight / rowH));
      const n = e.items.length;
      // Keep the selection in view, scrolling a row at a time like the iPod.
      if (e.sel < e.top) e.top = e.sel;
      if (e.sel >= e.top + fits) e.top = e.sel - fits + 1;
      e.top = Math.max(0, Math.min(e.top, Math.max(0, n - fits)));
      rows.style.transform = `translateY(${-e.top * rowH}px)`;
      e.pane.classList.toggle("scrolls", n > fits);
      if (n > fits) {
        const th = scroll.firstChild, h = scroll.clientHeight;
        th.style.height = Math.max(8, h * fits / n) + "px";
        th.style.top = (h - th.offsetHeight) * (e.top / Math.max(1, n - fits)) + "px";
      }
      setSide(e);
    }

    function setSide(e) {
      const art = e.screen.side ? e.screen.side(e.items[e.sel], e) : null;
      root.classList.toggle("split", !!art);
      if (!art) return;
      if (art.logo) {
        if (side.dataset.k !== "logo:" + art.logo) { side.dataset.k = "logo:" + art.logo; side.innerHTML = `<div class="logo"></div>`; side.firstChild.textContent = art.logo; }
        return;
      }
      if (side.dataset.k !== art.url) {
        side.dataset.k = art.url;
        side.innerHTML = `<img alt=""><img class="refl" alt=""><div class="cap"></div>`;
        side.querySelectorAll("img").forEach((im) => { im.src = art.url; im.onerror = () => { im.style.visibility = "hidden"; }; });
      }
      const cap = side.querySelector(".cap");
      cap.innerHTML = "<span></span>";
      cap.firstChild.textContent = art.caption || "";
      for (const line of [art.small, art.hint]) {
        if (!line) continue;
        const s = document.createElement("small");
        s.textContent = line;
        cap.appendChild(s);
      }
    }

    function firstSelectable(entry) {
      for (let i = 0; i < entry.items.length; i++) if (selectable(entry, i)) return i;
      return 0;
    }

    function show(screen, how) {
      const entry = { screen, sel: 0, top: 0 };
      const pane = build(entry);
      entry.sel = screen.start !== undefined ? screen.start(entry.items) : firstSelectable(entry);
      const old = stack[stack.length - 1];
      stack.push(entry);
      stage.appendChild(pane);
      fillValues(entry);
      slide(old && old.pane, pane, how === "none" ? 0 : 1);
      paint();
      if (screen.onShow) screen.onShow();
    }

    // Push slides the new screen in from the right; back slides it out again.
    function slide(from, to, dir) {
      // No animation for a page out of view (it would freeze half-way) or for
      // those who asked for less motion.
      if (document.hidden || matchMedia("(prefers-reduced-motion: reduce)").matches) dir = 0;
      if (!from || !dir) { if (from && from !== to) from.remove(); return; }
      to.style.transform = `translateX(${dir * 100}%)`;
      from.style.transform = "translateX(0)";
      void to.offsetWidth;
      to.classList.add("anim"); from.classList.add("anim");
      to.style.transform = "translateX(0)";
      from.style.transform = `translateX(${-dir * 100}%)`;
      // Settle at the end whether or not the browser ran the transition (a page
      // not being drawn doesn't).
      const done = () => {
        from.remove();
        to.classList.remove("anim");
        to.style.transition = "none";
        to.style.transform = "none";
        void to.offsetWidth;
        to.style.transition = "";
      };
      setTimeout(done, 240);
    }

    function back() {
      if (stack.length < 2) return false;
      const gone = stack.pop();
      const now = stack[stack.length - 1];
      // Rebuild the screen returned to, so values changed below show.
      const keep = { sel: now.sel, top: now.top };
      const oldPane = now.pane;
      const pane = build(now);
      now.sel = Math.min(keep.sel, Math.max(0, now.items.length - 1)); now.top = keep.top;
      if (oldPane) oldPane.remove();
      stage.appendChild(pane);
      fillValues(now);
      slide(gone.pane, pane, -1);
      paint();
      host.click();
      return true;
    }

    function refresh() {
      const e = stack[stack.length - 1];
      if (!e) return;
      const keep = { sel: e.sel, top: e.top };
      const old = e.pane;
      const pane = build(e);
      e.sel = Math.min(keep.sel, Math.max(0, e.items.length - 1)); e.top = keep.top;
      old.replaceWith(pane);
      fillValues(e);
      paint();
    }

    function move(d) {
      const e = stack[stack.length - 1];
      if (!e || e.screen.message || !e.items.length) return;
      let i = e.sel;
      for (let k = 0; k < e.items.length; k++) {
        const j = i + d;
        if (j < 0 || j >= e.items.length) break;
        i = j;
        if (selectable(e, i)) break;
      }
      if (i === e.sel || !selectable(e, i)) return;
      e.sel = i;
      paint();
      host.click();
    }

    function activate() {
      const e = stack[stack.length - 1];
      if (!e) return;
      if (e.screen.message) { if (e.screen.ok) e.screen.ok(); else back(); return; }
      const it = e.items[e.sel];
      if (!it || it.info) return;
      host.press();
      if (it.choices) { show(choiceScreen(it)); return; }
      if (it.go) { const s = it.go(); if (s) show(s); return; }
      if (it.act) { it.act(); fillValues(e); paint(); }
    }

    // A setting's options as their own list, the current one ticked, as the iPod's
    // Backlight and Clicker menus do.
    function choiceScreen(it) {
      const c = it.choices;
      return {
        title: it.label,
        start: () => Math.max(0, c.list.findIndex(([v]) => String(v) === String(c.get()))),
        items: () => c.list.map(([v, label]) => ({
          label, value: () => (String(v) === String(c.get()) ? "✓" : ""),
          act: () => { c.set(v); back(); },
        })),
      };
    }

    function adjust(dir) {
      const e = stack[stack.length - 1];
      if (!e || e.screen.message) return;
      const it = e.items[e.sel];
      if (!it) return;
      if (dir > 0 && it.alt) { host.press(); it.alt(); return; }
      if (it.adjust) { it.adjust(dir); fillValues(e); host.press(); return; }
      if (it.choices) {
        const c = it.choices, i = c.list.findIndex(([v]) => String(v) === String(c.get()));
        const j = Math.max(0, Math.min(c.list.length - 1, i + dir));
        if (j !== i) { c.set(c.list[j][0]); fillValues(e); host.press(); }
      }
    }

    function play() {
      const e = stack[stack.length - 1];
      if (!e) return;
      const it = e.items[e.sel];
      if (it && it.play) { host.press(); it.play(); }
      else if (e.screen.play) { host.press(); e.screen.play(); }
    }

    return {
      root,
      show: (screen) => show(screen),
      reset(screen) {
        while (stack.length) { const e = stack.pop(); if (e.pane) e.pane.remove(); }
        show(screen, "none");
      },
      back, refresh, move, activate, adjust, play, paint,
      depth: () => stack.length,
      message(title, text, small, ok) {
        show({ title, items: () => [], message: () => ({ text, small }), ok });
      },
      // The four buttons, the centre and the wheel, by name.
      input(name, d) {
        if (name === "turn") move(d > 0 ? 1 : -1);
        else if (name === "action") activate();
        else if (name === "menu") back();
        else if (name === "play") play();
        else if (name === "left") adjust(-1);
        else if (name === "right") adjust(1);
      },
      // Measured layout is needed to scroll: paint once shown, and again next frame.
      visible(on) { root.classList.toggle("on", on); if (on) { paint(); requestAnimationFrame(paint); } },
    };
  };
})();
