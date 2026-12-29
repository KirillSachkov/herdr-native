import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { runInNewContext } from "node:vm";

const probe = readFileSync(new URL("./ios-probe.js", import.meta.url), "utf8");

// The observer sees WebKit's measurements. Only the simulator can test the actual layout.
async function observe({ wide = true, scale = 1, left = 62, right = 62, closeX = 768,
    animated = false, covered = false, replies = [], marker = null, top = 62,
    innerWidth, innerHeight, offsetTop = 0 } = {}) {
    const reports = [], reloads = [];
    const insets = { paddingTop: "0px", paddingRight: "62px", paddingBottom: "21px", paddingLeft: "62px" };
    const rect = (left, top, width = 44, height = 44) =>
        ({ left, top, width, height, right: left + width, bottom: top + height });
    const target = box => ({ getBoundingClientRect: () => box, contains(hit) { return hit === this; } });
    const settings = target(rect(wide ? 740 : 330, 72)), close = target(rect(closeX, 8));
    const auto = target(rect(32, 660, 338)), login = target(rect(32, 240, 338));
    const screen = wide ? { width: 874, height: 402 } : { width: 402, height: 874 };
    if (!wide) Object.assign(insets, { paddingTop: top + "px", paddingRight: "10px", paddingLeft: "10px" });
    let tile, next, click;
    const grid = { append(node) { tile = node; } };
    const gallery = { open: false, showModal() { this.open = true; }, close() { this.open = false; } };
    const nodes = {
        "#settings": settings, "#gallery": gallery, "#gallery .grid": grid,
        "#login .scan": login, "#login .primary": login, "#reveal": login, "#key": login,
        "#gallery .heading button": close, 'meta[name="theme-color"]': { content: "#efefed" },
    };
    const document = {
        documentElement: { dataset: { theme: "paper" } }, body: { appendChild() {} },
        addEventListener(name, fn) { if (name === "click") click = fn; }, querySelector: key => nodes[key],
        createElement: () => ({
            ...target(rect(62, 60, 310, 233)), style: {},
            remove() { if (this === tile) tile = undefined; },
        }),
        elementFromPoint: (x, y) => {
            if (gallery.open) return y < 60 && !covered ? close : tile;
            if (nodes["dialog[open]"]) return auto;
            return y < 200 ? settings : login;
        },
        getAnimations: () => animated && gallery.open ? [{}] : [],
    };
    await runInNewContext(probe, {
        document, screen, innerWidth: innerWidth ?? screen.width, innerHeight: innerHeight ?? screen.height,
        visualViewport: { scale, offsetTop, offsetLeft: 0 },
        navigator: { standalone: true, serviceWorker: { ready: Promise.resolve(), controller: {} } },
        sessionStorage: { getItem: () => marker, setItem: (_, value) => marker = value },
        location: { reload: () => reloads.push(marker) }, AbortSignal,
        localStorage: { theme: "auto" }, matchMedia: q => ({ matches: q.includes("motion") }),
        getComputedStyle: node => ({
            ...insets, ...(node === gallery && { paddingLeft: left + "px", paddingRight: right + "px" }),
            animationName: "none",
            colorScheme: "light", getPropertyValue: () => "#efefed",
        }),
        setTimeout(fn) { next = fn; },
        fetch: async (_, options) => {
            reports.push(JSON.parse(options.body));
            const answer = replies.shift() ?? "";
            if (answer instanceof Error) throw answer;
            return { ok: typeof answer === "string", status: answer, text: async () => answer };
        },
    });
    assert.equal(gallery.open, false);
    assert.equal(tile, undefined);
    return {
        reloads,
        get state() { return reports.at(-1); },
        async poll() {
            const fn = next;
            next = undefined;
            await fn();
        },
        async tap(settingsButton, isTrusted = true) {
            const selector = settingsButton ? "#settings" : "#themes button";
            const target = { closest: key => key === selector ? target : null, querySelector: () => true };
            click({ isTrusted, target });
            nodes["dialog[open]"] = settingsButton;
            nodes["dialog[open] #themes .auto"] = settingsButton ? { closest: () => auto } : null;
            await this.poll();
        },
    };
}

test("landscape requires safe gallery padding, reachable close and reduced motion while open", async () => {
    assert.equal((await observe()).state.gallery, true);
    // A centred dialog can hide missing padding on a large screen even when the close button fits.
    assert.equal((await observe({ left: 12 })).state.gallery, false);
    assert.equal((await observe({ right: 12 })).state.gallery, false);
    assert.equal((await observe({ covered: true })).state.gallery, false);
    assert.equal((await observe({ closeX: 810 })).state.gallery, false);
    assert.equal((await observe({ animated: true })).state.gallery, false);
});

test("standalone taps use measured targets at 1x and require trusted clicks even with saved auto", async () => {
    const page = await observe({ wide: false });
    assert.equal(page.state.clicked, false);
    assert.deepEqual(page.state.tap, { name: "settings", x: 352, y: 94, width: 402, height: 874 });
    await page.tap(true);
    assert.deepEqual(page.state.tap, { name: "auto", x: 201, y: 682, width: 402, height: 874 });
    assert.equal(page.state.visible, true);
    await page.tap(false, false);
    assert.equal(page.state.clicked, false);
    await page.tap(true);
    await page.tap(false);
    assert.equal(page.state.clicked, true);
    assert.equal(page.state.tap, null);
    assert.equal((await observe({ wide: false, scale: 2 })).state.tap, null);
});

test("portrait targets use viewport coordinates and retain screen height for the native check", async () => {
    const belowBar = { wide: false, top: 0, innerHeight: 812 };
    const page = await observe(belowBar);
    assert.deepEqual(page.state.tap, { name: "settings", x: 352, y: 94, width: 402, height: 812 });
    assert.deepEqual(page.state.viewport, { width: 402, height: 812, screenHeight: 874 });
    await page.tap(true);
    assert.deepEqual(page.state.tap, { name: "auto", x: 201, y: 682, width: 402, height: 812 });
    for (const change of [{ top: 62 }, { innerHeight: 874 }, { innerHeight: 875 }, { innerWidth: 401 },
        { offsetTop: 1 }, { scale: 2 }]) {
        assert.equal((await observe({ ...belowBar, ...change })).state.tap, null);
    }
});

test("a dropped result can be retried and only the next page acknowledges a reload", async () => {
    for (const action of ["refresh", "offline"]) {
        const page = await observe({ replies: [new TypeError("disconnected"), action] });
        assert.deepEqual(page.reloads, []);
        await page.poll();
        assert.deepEqual(page.reloads, [action]);
        assert.equal(page.state.offline, false);
        assert.equal(page.state.refreshed, false);
        const next = await observe({ marker: page.reloads[0] });
        assert.equal(next.state.offline, action === "offline");
        assert.equal(next.state.refreshed, action === "refresh");
    }
});

test("transport retries stop after three attempts and do not hide HTTP or protocol failures", async () => {
    const replies = Array(4).fill(new DOMException("timeout", "TimeoutError"));
    const page = await observe({ replies });
    await page.poll();
    await page.poll();
    await assert.rejects(page.poll(), /timeout/);
    await assert.rejects(observe({ replies: [403] }), /403/);
    await assert.rejects(observe({ replies: ["unknown"] }), /unknown/);
    await assert.rejects(observe({ marker: "refresh", replies: ["refresh"] }), /refresh/);
});
