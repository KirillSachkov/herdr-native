// Appended only to the loopback test copy of app.js. The companion, CSS,
// manifest, icons and worker come from Native. No camera, keys or pairing.
;(async () => {
    const standalone = !!navigator.standalone || matchMedia("(display-mode: standalone)").matches;
    const reduce = matchMedia("(prefers-reduced-motion: reduce)");
    const dark = matchMedia("(prefers-color-scheme: dark)");
    const html = document.documentElement;
    // Snapshot once. The requesting document must not acknowledge its own reload.
    const reloaded = sessionStorage.getItem("test-reloading");
    const offline = reloaded === "offline";
    const seen = new Set();
    let motion = false;
    for (const event of ["transitionrun", "animationstart"]) {
        document.addEventListener(event, () => { if (reduce.matches) motion = true; }, true);
    }
    document.addEventListener("click", event => {
        if (event.isTrusted && reduce.matches) {
            if (event.target.closest("#settings")) seen.add("settings");
            if (seen.has("settings") && event.target.closest("#themes button")?.querySelector(".auto")) {
                seen.add("auto");
            }
        }
    }, true);

    function geometry() {
        const sample = document.createElement("span");
        const edges = ["Top", "Right", "Bottom", "Left"];
        sample.className = "snapshot";
        sample.style.position = "fixed";
        sample.style.visibility = "hidden";
        sample.style.pointerEvents = "none";
        for (const edge of edges) {
            sample.style["padding" + edge] = "env(safe-area-inset-" + edge.toLowerCase() + ")";
        }
        document.body.appendChild(sample);
        const insets = edges.map(side => parseFloat(getComputedStyle(sample)["padding" + side]));
        const noSpinner = getComputedStyle(sample, "::after").animationName === "none";
        sample.remove();

        const padded = node => edges.every((edge, i) =>
            parseFloat(getComputedStyle(node)["padding" + edge]) + 0.5 >= insets[i]);
        const [top, right, bottom, left] = insets;
        const wide = innerWidth > innerHeight;
        const targets = ["#settings"];
        if (!wide) targets.push("#login .scan", "#reveal", "#login .primary", "#key");
        function reachable(node) {
            if (!node) return false;
            const r = node.getBoundingClientRect();
            const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
            return r.width >= 44 && r.height >= 44 && r.top >= top - 0.5 && r.bottom <= innerHeight - bottom + 0.5 &&
                r.left >= left - 0.5 && r.right <= innerWidth - right + 0.5 && node.contains(hit);
        }
        // While Settings is modal, the login controls behind it should not be hittable.
        const choosing = seen.has("settings") && !seen.has("auto");
        const button = choosing ? document.querySelector("dialog[open] #themes .auto")?.closest("button")
            : document.querySelector("#settings");
        const visible = choosing ? reachable(button) : targets.every(selector => reachable(document.querySelector(selector)));
        // A shorter web view must start below the actual status bar. XCTest
        // checks its native frame before using these viewport-relative points.
        const viewport = standalone && innerHeight > innerWidth && bottom > 0 &&
            visualViewport.scale === 1 && !visualViewport.offsetTop && !visualViewport.offsetLeft &&
            innerWidth === screen.width && ((top > 0 && innerHeight === screen.height) ||
                (top === 0 && innerHeight < screen.height))
            ? { width: innerWidth, height: innerHeight, screenHeight: screen.height } : null;
        let tap = null;
        if (viewport && !offline && !seen.has("auto") && visible) {
            const r = button.getBoundingClientRect();
            tap = { name: choosing ? "auto" : "settings", x: r.left + r.width / 2, y: r.top + r.height / 2,
                width: innerWidth, height: innerHeight };
        }

        // The modal sits outside body padding. Use the real dialog with a single
        // unloaded thumbnail, without pairing or asking for any pictures.
        function checkGallery() {
            const panel = document.querySelector("#gallery");
            const grid = document.querySelector("#gallery .grid");
            const close = document.querySelector("#gallery .heading button");
            if (!panel || !grid || grid.childElementCount || document.querySelector("dialog[open]")) return false;
            const tile = document.createElement("button");
            tile.className = "snapshot";
            grid.append(tile);
            try {
                panel.showModal();
                return padded(panel) && reachable(close) && reachable(tile) &&
                    getComputedStyle(tile, "::after").animationName === "none" && !document.getAnimations().length;
            } finally {
                panel.close();
                tile.remove();
            }
        }
        const gallery = standalone && wide && checkGallery();
        return { insets, padded: padded(document.body), wide, visible, noSpinner, gallery, viewport, tap };
    }
    let installed = false, failures = 0;
    navigator.serviceWorker.ready.then(() => { installed = true; });
    async function report() {
        if (!document.hidden) {
            const state = {
                standalone, offline, refreshed: reloaded === "refresh",
                installed, controlled: !!navigator.serviceWorker.controller,
                ...geometry(), reduced: reduce.matches, still: !motion && !document.getAnimations().length,
                clicked: seen.has("settings") && seen.has("auto") && localStorage.theme === "auto",
                dark: dark.matches, theme: html.dataset.theme, scheme: getComputedStyle(html).colorScheme,
                chrome: getComputedStyle(html).getPropertyValue("--chrome").trim(),
                meta: document.querySelector('meta[name="theme-color"]').content,
            };
            let action;
            try {
                const response = await fetch("/__state", {
                    method: "POST", body: JSON.stringify(state), signal: AbortSignal.timeout(1250),
                });
                if (!response.ok) throw new Error("Observer HTTP " + response.status);
                action = await response.text();
                failures = 0;
            } catch (error) {
                if (!["TypeError", "TimeoutError", "AbortError"].includes(error.name) || ++failures > 3) throw error;
                // Poll again with a fresh measurement, including any system switch.
                setTimeout(report, 250);
                return;
            }
            if (action) {
                if (!["refresh", "offline"].includes(action) || reloaded === action || offline) {
                    throw new Error("Unexpected observer action " + action);
                }
                sessionStorage.setItem("test-reloading", action);
                location.reload();
                return;
            }
        }
        setTimeout(report, 250);
    }
    await report();
})()
