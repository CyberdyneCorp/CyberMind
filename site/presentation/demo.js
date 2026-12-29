// Slide 9: the real editor in a frame, loaded only on request and removed when the talk goes on.

/** Leaves the editor. The app does not use these keys, and Tab, Escape and F6 have a meaning there. */
const isWayOut = ({ key, ctrlKey, altKey }) => key === "F6" && ctrlKey && !altKey;

export function setUpDemo(place, start, onClose) {
  const invitation = [...place.children];

  function open() {
    const row = document.createElement("div");
    row.className = "demo-close";
    row.innerHTML = `<p id="way-out">The keyboard now belongs to the editor. <kbd>Ctrl</kbd>+<kbd>F6</kbd> brings it back here.</p>
      <button class="button" type="button" aria-describedby="way-out">Close the editor</button>`;
    const button = row.querySelector("button");
    button.addEventListener("click", () => {
      close();
      onClose();
    });
    const frame = document.createElement("iframe");
    frame.title = "CyberMind editor, leave it with Ctrl+F6";
    frame.allow = "clipboard-read; clipboard-write; fullscreen";
    frame.src = "../app/";
    frame.addEventListener("load", () => {
      letOut(frame, button);
      frame.focus();
    });
    place.replaceChildren(row, frame);
  }

  function close() {
    if (place.querySelector("iframe")) place.replaceChildren(...invitation);
  }

  start.hidden = false;
  start.addEventListener("click", open);
  return { close };
}

/** Listens before the editor does, which is possible because it comes from the same site. */
function letOut(frame, button) {
  const leave = (event) => {
    if (!isWayOut(event)) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    button.focus();
  };
  frame.contentWindow.addEventListener("keydown", leave, { capture: true });
}
