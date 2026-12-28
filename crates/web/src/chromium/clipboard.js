// A headless browser's own clipboard is separate from the desktop's.
// The isolated world and the window both check the gesture and focus.
(() => {
  const board = navigator.clipboard;
  if (!board || window !== top) return;
  board.writeText = async text => {
    const value = String(text);
    if (!navigator.userActivation.isActive || value.length > 1048576) {
      throw new DOMException("Clipboard write requires a user action", "NotAllowedError");
    }
    dispatchEvent(new CustomEvent("herdr-write-text", {detail:value}));
  };
})();
