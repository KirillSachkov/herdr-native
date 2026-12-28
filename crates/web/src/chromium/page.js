// Runs only in the isolated preview world. No callback is exported into
// the document's JavaScript environment. The Rust side checks gestures.
(() => {
  if (top !== self || location.protocol !== "https:") return;
  const post = globalThis.herdrPreviewEvent;
  delete globalThis.herdrPreviewEvent;
  const emit = payload => post(JSON.stringify(payload));
  addEventListener("DOMContentLoaded", () => {
    const title = () => emit({title: document.title.slice(0, 2048)});
    title();
    new MutationObserver(title).observe(document.head ?? document, {subtree:true, childList:true, characterData:true});
    requestAnimationFrame(() => requestAnimationFrame(() => emit({painted:true})));
  }, {once:true});
  addEventListener("loadedmetadata", ({target}) => {
    if (target instanceof HTMLVideoElement) emit({movie:[target.videoWidth, target.videoHeight]});
  }, true);
  addEventListener("error", ({target}) => {
    if (target instanceof HTMLVideoElement) emit({failed:true});
  }, true);
  // Links to anchors on this document still scroll with browser semantics.
  addEventListener("click", e => {
    if (e.button || e.defaultPrevented || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const a = e.composedPath().find(n => n instanceof HTMLAnchorElement && n.href);
    if (!a || !/^(?:https?|mailto|tel):$/.test(a.protocol)) return;
    if (a.hasAttribute("download") && a.origin === location.origin) {
      e.preventDefault();
      if (a.href.length < 32768) emit({download:a.href, suggested:a.download.slice(0,255)});
    } else if (a.href.split("#")[0] !== location.href.split("#")[0] || a.target === "_blank") {
      e.preventDefault();
      if (a.href.length < 32768) emit({link:a.href});
    }
  });
  const selected = () => {
    const el = document.activeElement;
    if (el instanceof HTMLInputElement && el.type === "password") return "";
    if ((el instanceof HTMLTextAreaElement || el instanceof HTMLInputElement) && el.selectionStart != null) {
      return el.value.slice(el.selectionStart,el.selectionEnd);
    }
    return String(getSelection());
  };
  addEventListener("herdr-write-text", e => {
    if (navigator.userActivation.isActive && typeof e.detail === "string" && e.detail.length <= 1048576) {
      emit({copied:e.detail});
    }
  });
  const copied = e => {
    const text = selected().slice(0,1048576);
    queueMicrotask(() => {
      const own = e.clipboardData?.getData("text/plain");
      if (own || text) emit({copied:(own || text).slice(0,1048576)});
    });
  };
  for (const type of ["copy","cut"]) addEventListener(type, copied);
  let cursor = "";
  addEventListener("mousemove", e => {
    const el = e.composedPath()[0];
    if (!(el instanceof Element)) return;
    const css = getComputedStyle(el).cursor;
    const now = css !== "auto" ? css.split(",").pop().trim() :
      el.isContentEditable || el.matches("textarea,input:not([type]),input[type=text]") ? "text" : "default";
    if (cursor !== now) emit({cursor:cursor=now});
  }, {capture:true, passive:true});

  // Reuse the native context-menu adapter inside this isolated scope.
  const webkit = {messageHandlers:{filePress:{postMessage:value => {
    if (Array.isArray(value)) emit({menu:value});
  }}}};
  // CONTEXT_MENU

  // Select control adapted from KirillSachkov/herdr-kit
  // ee91d78220cf5ca15662f83687308ade901e33b2, src/page.js (MIT, see licenses/herdr-kit-MIT.txt).
  // The list of a <select> is a window of the system, which isn't there: the same list, drawn in the page.
  let list = null;
  const shut = () => { list?.host.remove(); list = null; };
  const drop = el => {
    shut();
    const host = document.createElement("div"), root = host.attachShadow({ mode: "closed" }), box = el.getBoundingClientRect(), look = getComputedStyle(el);
    host.style.cssText = "all:initial;position:fixed;inset:auto;margin:0;border:0;padding:0;background:none;overflow:visible;z-index:2147483647";
    root.innerHTML = `<style>div{box-sizing:border-box}.l{position:fixed;overflow:auto;padding:4px;border-radius:8px;border:1px solid #8884;background:Canvas;color:CanvasText;box-shadow:0 8px 28px #0004;font:13px system-ui}.o{padding:5px 10px;border-radius:5px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;cursor:default}.o.g{font-weight:600;opacity:.6}.o.x{opacity:.4}.o.n{background:#3b82f6;color:#fff}.i{padding-left:22px}</style>`;
    const l = document.createElement("div");
    l.className = "l";
    l.style.colorScheme = look.colorScheme === "normal" ? "light" : look.colorScheme;
    const rows = [];
    for (const o of el.querySelectorAll("optgroup,option")) {
      if (o.hidden || getComputedStyle(o).display === "none") continue;
      const group = o.tagName === "OPTGROUP", off = o.disabled || o.parentElement.disabled, r = document.createElement("div");
      r.className = `o${group ? " g" : off ? " x" : ""}${o.parentElement !== el ? " i" : ""}`;
      r.textContent = (group ? o.label : o.label || o.text) || " ";
      l.append(r);
      if (group || off) continue;
      rows.push({ r, o });
      r.addEventListener("mousemove", () => list && mark(rows.findIndex(x => x.r === r), false));
      r.addEventListener("mouseup", () => pick(o));
    }
    root.append(l); document.documentElement.append(host);
    host.popover = "manual"; host.showPopover?.();
    list = { host, el, rows, at: -1 };
    const under = innerHeight - box.bottom - 8, tall = Math.min(l.offsetHeight, 420), up = under < tall && box.top > under;
    Object.assign(l.style, { minWidth: `${Math.min(box.width, innerWidth - 8)}px`, maxWidth: `${innerWidth - 8}px`, maxHeight: `${Math.min(tall, up ? box.top - 8 : under)}px` });
    Object.assign(l.style, { left: `${Math.max(4, Math.min(box.left, innerWidth - l.offsetWidth - 4))}px`, ...(up ? { bottom: `${innerHeight - box.top + 4}px` } : { top: `${box.bottom + 4}px` }) });
    mark(rows.findIndex(x => x.o.selected), true);
  };
  const mark = (i, show) => { list.rows[list.at]?.r.classList.remove("n"); list.at = i; const r = list.rows[i]?.r; r?.classList.add("n"); if (show) r?.scrollIntoView({ block: "nearest" }); };
  const pick = o => {
    const { el } = list;
    shut();
    if (o.selected) return;
    o.selected = true;
    for (const type of ["input", "change"]) el.dispatchEvent(new Event(type, { bubbles: true }));
  };
  const single = e => { const el = e.composedPath()[0]?.closest?.("select"); return el && !el.multiple && el.size < 2 && !el.disabled ? el : null; };
  addEventListener("mousedown", e => {
    if (list && e.composedPath().includes(list.host)) return e.preventDefault();
    const el = single(e), was = list?.el;
    shut();
    if (!el || e.button) return;
    e.preventDefault(); el.focus();
    if (el !== was) drop(el);
  }, true);
  addEventListener("keydown", e => {
    const el = single(e);
    if (!list) { if (el && [" ", "Enter", "ArrowDown", "ArrowUp"].includes(e.key)) { e.preventDefault(); drop(el); } return; }
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key], { rows, at } = list;
    if (step) mark(Math.max(0, Math.min(rows.length - 1, at + step)), true);
    else if (e.key === "Enter" || e.key === " ") rows[at] ? pick(rows[at].o) : shut();
    else if (e.key === "Escape" || e.key === "Tab") shut();
    else if (e.key.length === 1) { const k = e.key.toLowerCase(), n = rows.length, i = [...Array(n).keys()].map(i => (at + 1 + i) % n).find(i => rows[i].r.textContent.trim().toLowerCase().startsWith(k)); if (i !== undefined) mark(i, true); }
    if (e.key !== "Tab") { e.preventDefault(); e.stopPropagation(); }
  }, true);
  for (const type of ["resize", "blur"]) addEventListener(type, shut);
  addEventListener("scroll", e => { if (list && e.target !== list.host) shut(); }, { capture: true, passive: true });
})();
