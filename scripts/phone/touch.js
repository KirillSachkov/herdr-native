// An isolated desktop browser has no notch. Substitute the insets in the
// actual companion rules, including those for dialogs in the top layer.
(selector, minimum, area) => {
    const styles = new Map(), offsets = new Map();
    function substitute(rules) {
        for (const rule of rules) {
            if (rule.cssRules) substitute(rule.cssRules);
            if (!rule.style) continue;
            const before = rule.style.cssText;
            const after = before.replace(/env\(safe-area-inset-(\w+)\)/g, (_, key) => area[key] + "px");
            if (before === after) continue;
            styles.set(rule, before);
            rule.style.cssText = after;
        }
    }
    try {
        for (const sheet of document.styleSheets) substitute(sheet.cssRules);
        if (!styles.size || !matchMedia("(prefers-reduced-motion: reduce)").matches)
            return "missing safe area or motion emulation";
        let count = 0;
        for (const el of document.querySelectorAll(selector)) {
            if (!el.getClientRects().length) continue;
            for (let p = el.parentElement; p; p = p.parentElement) {
                if (!offsets.has(p)) offsets.set(p, [p.scrollLeft, p.scrollTop]);
            }
            // Long forms and pickers may scroll. Each target must be fully
            // reachable in its normal scroll container after that scroll.
            el.scrollIntoView({block: "nearest", inline: "nearest", behavior: "instant"});
            const r = el.getBoundingClientRect();
            const name = el.id || el.dataset.icon || el.tagName;
            if (r.width < 36 || r.height < 36) return "undersized " + name;
            if (el.matches("article .snapshot")) {
                const pane = el.closest("main").getBoundingClientRect();
                if (r.top < pane.top - 1 || r.bottom > pane.bottom + 1)
                    return "thumbnail clipped by chat";
            }
            // Scrolling can round a fractional pixel at either edge.
            if (r.left < area.left - 1 || r.right > innerWidth - area.right + 1 ||
                r.top < area.top - 1 || r.bottom > innerHeight - area.bottom + 1)
                return "outside safe area " + name;
            const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
            if (!el.contains(hit)) return "covered " + name;
            count++;
        }
        if (document.getAnimations().length) return "motion while reduced";
        return count >= minimum ? "ok" : "missing controls";
    } finally {
        for (const [rule, style] of styles) rule.style.cssText = style;
        for (const [el, [x, y]] of offsets) el.scrollTo(x, y);
    }
}
