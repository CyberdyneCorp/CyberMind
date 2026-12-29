// Ties the page to the scene: how far the reader has scrolled, which text shows, and where the map has room.

import { STEPS } from "./steps.js";

const MARGIN = 16;

/** Phones held sideways. The same limits are in story.css. */
export const isLow = ({ width, height }) => height <= 544 && width >= 640;

export class Scroll {
  #texts;
  #links;
  #current = -1;

  constructor(story) {
    this.track = story.querySelector(".track");
    this.view = story.querySelector(".view");
    this.nav = story.querySelector(".forms");
    this.#texts = STEPS.map(({ id }) => story.querySelector(`#${id}`));
    this.#links = STEPS.map(({ id }) => this.nav.querySelector(`a[href="#${id}"]`));
    this.#links.forEach((link, index) =>
      link.addEventListener("click", (event) => {
        event.preventDefault();
        history.replaceState(null, "", link.hash);
        this.goTo(index);
      }),
    );
    // A text that has faded out can still get the focus from the keyboard. Then the page goes there.
    this.#texts.forEach((text, index) =>
      text.addEventListener("focusin", () => {
        if (Math.abs(this.position - index) > 0.4) this.goTo(index);
      }),
    );
  }

  get #length() {
    return (this.track.offsetHeight - this.view.offsetHeight) / (STEPS.length - 1);
  }

  /** 0 at the first step, 1 at the second and so on. */
  get position() {
    const passed = -this.track.getBoundingClientRect().top / this.#length;
    return Math.min(STEPS.length - 1, Math.max(0, passed));
  }

  goTo(index, behavior = "smooth") {
    const top = window.scrollY + this.track.getBoundingClientRect().top + index * this.#length;
    window.scrollTo({ top, behavior });
  }

  goToHash() {
    const index = STEPS.findIndex(({ id }) => `#${id}` === location.hash);
    if (index > 0) this.goTo(index, "instant");
  }

  /** Shows the text of a step. The styles fade it in. */
  show(step) {
    if (step === this.#current) return;
    this.#texts.forEach((text, index) => text.classList.toggle("away", index !== step));
    this.#links[this.#current]?.removeAttribute("aria-current");
    this.#links[step].setAttribute("aria-current", "step");
    this.#revealLink(this.#links[step]);
    this.#current = step;
  }

  /** On phones the list of forms is wider than the screen. */
  #revealLink(link) {
    const list = link.closest("ol");
    list.scrollTo({ left: link.offsetLeft - (list.clientWidth - link.offsetWidth) / 2, behavior: "smooth" });
  }

  /** The part of the view without text, for each step. */
  areas() {
    const view = this.view.getBoundingClientRect();
    const floor = this.nav.getBoundingClientRect().top - view.top - MARGIN / 2;
    const wide = view.width >= 900;
    return STEPS.map((step, index) => {
      const text = this.#texts[index].querySelector(".text").getBoundingClientRect();
      if (isLow(view) || (step.beside && wide)) return this.#beside(text, view, floor);
      const top = text.bottom - view.top + MARGIN;
      return { left: MARGIN, top, width: view.width - 2 * MARGIN, height: Math.max(120, floor - top) };
    });
  }

  #beside(text, view, floor) {
    const left = text.right - view.left + 2 * MARGIN;
    const top = document.querySelector(".site-header").offsetHeight + MARGIN;
    return { left, top, width: view.width - left - 2 * MARGIN, height: floor - top };
  }
}
