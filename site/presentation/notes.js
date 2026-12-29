// Speaker notes: over the slide, or alone in a second window that follows the first one.

const paragraphs = (slide) => [...slide.querySelectorAll(".notes p")].map((p) => p.cloneNode(true));

function line(tag, text) {
  const node = document.createElement(tag);
  node.textContent = text;
  return node;
}

export function showNotes(panel, slides, index) {
  const slide = slides[index];
  const next = slides[index + 1];
  panel.replaceChildren(
    line("h2", `${index + 1}. ${slide.dataset.short}`),
    ...paragraphs(slide),
    line("p", `${next ? `Next: ${next.dataset.short}. ` : ""}Go on at about ${slide.dataset.by}.`),
  );
  panel.scrollTop = 0;
}

/** The second window: it has the notes instead of the slides. */
export class SpeakerView {
  constructor({ panel, slides }) {
    Object.assign(this, { panel, slides });
    panel.hidden = false;
  }

  show(index) {
    showNotes(this.panel, this.slides, index);
  }
}

/** Tells the other window which slide is shown, and hears it from there. */
export function connectWindows(onSlide) {
  if (!("BroadcastChannel" in window)) return () => {};
  const channel = new BroadcastChannel("cybermind-presentation");
  channel.addEventListener("message", ({ data }) => onSlide(data));
  return (index) => channel.postMessage(index);
}
