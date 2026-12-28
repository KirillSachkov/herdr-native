// Use a video track painted from the actual desktop invitation. The
// companion still has to find the QR in a video frame and decode it.
if (["127.0.0.1", "localhost"].includes(location.hostname)) {
  // Only test-origin sockets exist in this isolated tab. Drop a connection
  // after part one, before the second file read, and observe a fresh retry.
  const sockets = new Set();
  // Observe the sizes and lifetime of local object URLs, without a network
  // request to a blob URL or any weakening of the companion's content policy.
  const urls = window.pictureSizes = new Map();
  const create = URL.createObjectURL.bind(URL);
  const revoke = URL.revokeObjectURL.bind(URL);
  URL.createObjectURL = blob => {
    const url = create(blob);
    urls.set(url,blob.size);
    return url;
  };
  URL.revokeObjectURL = url => {
    urls.delete(url);
    return revoke(url);
  };
  window.WebSocket = class extends WebSocket {
    constructor(...args) {
      super(...args);
      sockets.add(this);
      this.addEventListener("close", () => sockets.delete(this), {once:true});
      if (window.stallAfterLogin) {
        let received = 0;
        this.addEventListener("message", event => {
          // A paired reconnect receives the hello and acceptance before
          // waiting for its first batch. Keep the second phone untouched.
          if (++received > 2) event.stopImmediatePropagation();
        });
      }
    }
  };
  window.testReconnect = hidden => {
    if (sockets.size !== 2) throw Error("Expected two online computers");
    const timer = window.setTimeout;
    const clock = window.retries = {delays: [], deadlines: 0};
    window.stallAfterLogin = true;
    Object.defineProperty(document, "hidden", {configurable: true, value: hidden});
    // Measure the real companion's requested delays. Advance only its
    // initial-data deadline and redial timers to keep this check short.
    window.setTimeout = (f, delay, ...args) => {
      if (delay === 12000) {
        ++clock.deadlines;
        return timer(f, 140, ...args);
      }
      if ([2000, 4000, 8000, 10000, 16000, 30000].includes(delay)) {
        clock.delays.push(delay);
        if (clock.delays.length === 5) {
          window.setTimeout = timer;
          delete document.hidden;
          window.stallAfterLogin = false;
        }
        return timer(f, 140, ...args);
      }
      return timer(f, delay, ...args);
    };
    sockets.values().next().value.close();
  };
  const readPart = FileReader.prototype.readAsDataURL;
  FileReader.prototype.readAsDataURL = function(chunk) {
    if (window.partSizes) {
      window.partSizes.push(chunk.size);
      if (window.partSizes.length === 2) {
        window.progress = document.querySelector("#file").textContent;
        window.locked = document.querySelector("textarea").readOnly;
        for (const socket of sockets) socket.close();
        return;
      }
    }
    return readPart.call(this, chunk);
  };
  Object.defineProperty(navigator, "language", {value:"LANGUAGE"});
  Object.defineProperty(navigator.clipboard, "writeText", {
    value: async text => {
      if (window.rejectCopy) throw new DOMException("Test clipboard unavailable","NotAllowedError");
      window.copied = text;
    }
  });
  // Keep the OS clipboard and share sheet untouched. Read exactly the
  // image and file supplied by the unmodified companion in this tab.
  Object.defineProperty(navigator.clipboard, "write", {
    value: async ([item]) => {
      const png = await item.getType("image/png");
      const image = await createImageBitmap(png);
      window.copiedImage = [png.type, image.width, image.height];
      image.close();
    }
  });
  Object.defineProperty(navigator, "canShare", {value: ({files}) => files.length === 1});
  Object.defineProperty(navigator, "share", {
    value: async ({files:[file]}) => {
      window.sharedImage = [file.name, file.type, file.size];
    }
  });
  Object.defineProperty(navigator.mediaDevices, "getUserMedia", {
    value: async () => {
      if (!window.invite) throw new DOMException("Test camera unavailable", "NotAllowedError");
      const rows = window.invite;
      const frame = document.createElement("canvas");
      frame.width = frame.height = (rows.length + 8) * 8;
      const ctx = frame.getContext("2d");
      ctx.fillStyle = "white";
      ctx.fillRect(0, 0, frame.width, frame.height);
      ctx.fillStyle = "black";
      rows.forEach((row, y) => Array.from(row).forEach((value, x) => {
        if (value === "1") ctx.fillRect((x + 4) * 8, (y + 4) * 8, 8, 8);
      }));
      window.stream = frame.captureStream(10);
      return window.stream;
    }
  });
}
