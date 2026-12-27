// Use a video track painted from the actual desktop invitation. The
// companion still has to find the QR in a video frame and decode it.
if (location.hostname === "127.0.0.1") {
  // Only test-origin sockets exist in this isolated tab. Drop a connection
  // after part one, before the second file read, and observe a fresh retry.
  const sockets = new Set();
  window.WebSocket = class extends WebSocket {
    constructor(...args) {
      super(...args);
      sockets.add(this);
      this.addEventListener("close", () => sockets.delete(this), {once:true});
    }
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
    value: async text => { window.copied = text; }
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
