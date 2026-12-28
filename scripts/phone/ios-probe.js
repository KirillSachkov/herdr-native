// Appended only to the loopback test copy of app.js. The companion, CSS,
// manifest, icons and worker come from Native. No camera, keys or pairing.
;(async () => {
    const standalone = !!navigator.standalone || matchMedia("(display-mode: standalone)").matches;
    const reduce = matchMedia("(prefers-reduced-motion: reduce)");
    const dark = matchMedia("(prefers-color-scheme: dark)");
    const html = document.documentElement;
    const offline = sessionStorage.getItem("test-reloading") === "yes";
    const seen = new Set();
    let motion = false;
    for (const event of ["transitionrun", "animationstart"]) {
        document.addEventListener(event, () => { if (reduce.matches) motion = true; }, true);
    }
    document.addEventListener("click", event => {
        if (event.isTrusted && reduce.matches) {
            if (event.target.closest("#settings")) seen.add("settings");
            if (event.target.closest("#themes button")?.querySelector(".auto")) seen.add("auto");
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

        const padded = edges.every((edge, i) =>
            parseFloat(getComputedStyle(document.body)["padding" + edge]) + 0.5 >= insets[i]);
        const [top, right, bottom, left] = insets;
        const wide = innerWidth > innerHeight;
        const targets = ["#settings"];
        if (!wide) targets.push("#login .scan", "#reveal", "#login .primary", "#key");
        const visible = targets.every(selector => {
            const node = document.querySelector(selector);
            if (!node) return false;
            const r = node.getBoundingClientRect();
            const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
            return r.width >= 44 && r.height >= 44 && r.top >= top - 0.5 && r.bottom <= innerHeight - bottom + 0.5 &&
                r.left >= left - 0.5 && r.right <= innerWidth - right + 0.5 && node.contains(hit);
        });
        return { insets, padded, wide, visible, noSpinner };
    }
    let installed = false;
    navigator.serviceWorker.ready.then(() => { installed = true; });
    async function report() {
        if (!document.hidden) {
            const state = {
                standalone, offline, installed, controlled: !!navigator.serviceWorker.controller,
                ...geometry(), reduced: reduce.matches, still: !motion && !document.getAnimations().length,
                clicked: seen.has("settings") && seen.has("auto") && localStorage.theme === "auto",
                dark: dark.matches, theme: html.dataset.theme, scheme: getComputedStyle(html).colorScheme,
                chrome: getComputedStyle(html).getPropertyValue("--chrome").trim(),
                meta: document.querySelector('meta[name="theme-color"]').content,
            };
            const response = await fetch("/__state", { method: "POST", body: JSON.stringify(state) });
            const action = await response.text();
            if (action === "offline") sessionStorage.setItem("test-reloading", "yes");
            if (action === "refresh" || action === "offline") {
                location.reload();
                return;
            }
        }
        setTimeout(report, 250);
    }
    await report();
})()
