// The deck: which slide is shown, and everything that changes it.

import { setUpChooser } from "./chooser.js";
import { setUpDemo } from "./demo.js";
import { setUpForms } from "./forms.js";
import { SpeakerView, connectWindows, showNotes } from "./notes.js";
import { setUpPrinting } from "./print.js";

const root = document.documentElement;
const find = (id) => document.getElementById(id);
const slides = [...document.querySelectorAll(".slide")];
const speaker = root.classList.contains("speaker");
const panel = find("notes");
const help = find("help");
const small = matchMedia("(max-width: 48rem), (max-height: 26rem)");

const state = { index: 0, overview: false };
let view;

// Showing

const slideOfAddress = () => {
  const number = Number.parseInt(location.hash.slice(1), 10);
  return number >= 1 && number <= slides.length ? number - 1 : 0;
};

function updateControls() {
  const { index, overview } = state;
  find("count").textContent = `${index + 1} / ${slides.length}`;
  find("progress").value = index + 1;
  find("bar").querySelector('[data-do="previous"]').disabled = index === 0;
  find("bar").querySelector('[data-do="next"]').disabled = index === slides.length - 1;
  find("bar").querySelector('[data-do="overview"]').setAttribute("aria-pressed", overview);
  cards.forEach((card, i) => card.toggleAttribute("aria-current", i === index));
}

function render() {
  const { index, overview } = state;
  root.classList.toggle("overview", overview);
  find("contents").inert = !overview;
  slides.forEach((slide, i) => (slide.inert = overview || i !== index));
  document.title = `${index + 1}. ${slides[index].dataset.short} | CyberMind`;
  updateControls();
  if (!panel.hidden) showNotes(panel, slides, index);
  view.show(index, overview);
}

/** After a change the reader is at the new slide, or at its card in the overview. */
function moveFocus() {
  if (speaker || help.open || find("bar").contains(document.activeElement)) return;
  if (state.overview) return cards[state.index].focus();
  slides[state.index].focus({ preventScroll: true });
}

function announce() {
  const { index, overview } = state;
  find("announce").textContent = overview ? "Overview of all slides" : `Slide ${index + 1} of ${slides.length}`;
}

function go(index, overview = false) {
  const target = Math.min(Math.max(index, 0), slides.length - 1);
  if (target === state.index && overview === state.overview) return;
  if (target !== state.index) demo.close();
  slides[target].scrollTop = 0;
  Object.assign(state, { index: target, overview });
  if (slideOfAddress() !== target) history.pushState(null, "", `#${target + 1}`);
  render();
  announce();
  moveFocus();
  tell(target);
}

// Actions of keys and buttons

function toggleNotes() {
  panel.hidden = !panel.hidden;
  find("bar").querySelector('[data-do="notes"]').setAttribute("aria-pressed", !panel.hidden);
  if (!panel.hidden) showNotes(panel, slides, state.index);
  // The slide gets lower, so nothing on it is covered.
  root.classList.toggle("with-notes", !panel.hidden);
  view.rebuild?.();
}

function toggleFullscreen() {
  if (document.fullscreenElement) document.exitFullscreen();
  else root.requestFullscreen?.().catch(() => {});
}

function openSpeakerWindow() {
  open(`?notes#${state.index + 1}`, "cybermind-notes", "width=760,height=640");
  help.close();
}

const actions = {
  next: () => go(state.index + 1),
  previous: () => go(state.index - 1),
  first: () => go(0),
  last: () => go(slides.length - 1),
  overview: () => !speaker && go(state.index, !state.overview),
  notes: () => !speaker && toggleNotes(),
  fullscreen: toggleFullscreen,
  help: () => (help.open ? help.close() : help.showModal()),
  speaker: openSpeakerWindow,
  leave: () => (state.overview ? go(state.index) : !panel.hidden && actions.notes()),
};

const KEYS = {
  ArrowRight: "next",
  ArrowDown: "next",
  PageDown: "next",
  ArrowLeft: "previous",
  ArrowUp: "previous",
  PageUp: "previous",
  Home: "first",
  End: "last",
  Escape: "leave",
  o: "overview",
  n: "notes",
  f: "fullscreen",
  "?": "help",
};

/** Up and down scroll first where a slide is taller than the window. */
function scrolls(key) {
  const slide = slides[state.index];
  const room = slide.scrollHeight - slide.clientHeight;
  if (state.overview || room < 2) return false;
  return key === "ArrowDown" ? slide.scrollTop < room - 1 : key === "ArrowUp" && slide.scrollTop > 0;
}

function actionOf(event) {
  if (event.key !== " ") return KEYS[event.key.length === 1 ? event.key.toLowerCase() : event.key];
  if (event.target.closest("button, a, summary")) return undefined;
  return event.shiftKey ? "previous" : "next";
}

function onKey(event) {
  if (event.ctrlKey || event.metaKey || event.altKey || (help.open && event.key !== "?")) return;
  if (scrolls(event.key)) return;
  const action = actionOf(event);
  if (!action) return;
  event.preventDefault();
  actions[action]();
}

function onClick(event) {
  const action = event.target.closest("[data-do]")?.dataset.do;
  if (!action) return;
  if (event.detail > 0) document.activeElement.blur(); // after a mouse click, Space belongs to the slides again
  actions[action]();
}

/** A swipe is a quick, mostly sideways move of one finger. */
function listenToTouch() {
  let start = null;
  addEventListener("touchstart", ({ touches }) => {
    start = touches.length === 1 ? { x: touches[0].clientX, y: touches[0].clientY } : null;
  }, { passive: true });
  addEventListener("touchend", ({ changedTouches: [touch] }) => {
    if (!start || state.overview || help.open || visualViewport?.scale > 1.05) return;
    const [x, y] = [touch.clientX - start.x, touch.clientY - start.y];
    if (Math.abs(x) > 50 && Math.abs(x) > 2 * Math.abs(y)) actions[x < 0 ? "next" : "previous"]();
  }, { passive: true });
}

// Setting up

function addCards() {
  return slides.map((slide, index) => {
    const item = document.createElement("li");
    const link = document.createElement("a");
    link.href = `#${index + 1}`;
    link.innerHTML = `<span class="number">${index + 1}</span> <span>${slide.dataset.short}</span>`;
    link.addEventListener("click", (event) => {
      if (event.ctrlKey || event.metaKey) return;
      event.preventDefault();
      go(index);
    });
    item.append(link);
    find("contents").firstElementChild.append(item);
    return link;
  });
}

const flat = {
  show(index, overview) {
    slides.forEach((slide, i) => slide.classList.toggle("shown", i === index && !overview));
  },
};

/** Without WebGL the slides change at once, and the overview is a list. */
function withoutMap() {
  root.classList.remove("in-3d");
  root.classList.add("list");
  for (const slide of slides) slide.removeAttribute("style");
  for (const card of cards) card.removeAttribute("style");
  find("backdrop").replaceChildren();
  return flat;
}

function hasWebGL() {
  const context = document.createElement("canvas").getContext("webgl2");
  context?.getExtension("WEBGL_lose_context")?.loseContext();
  return Boolean(context);
}

async function loadMap() {
  if (!hasWebGL()) return withoutMap();
  root.classList.add("in-3d");
  try {
    const { Map3d } = await import("./map3d.js");
    const canvas = find("world");
    canvas.addEventListener("webglcontextlost", () => {
      view = withoutMap();
      render();
    });
    return new Map3d({ backdrop: find("backdrop"), canvas, slides, cards, labels: find("labels"), index: state.index });
  } catch (error) {
    console.info("The deck goes on without 3D:", error.message);
    return withoutMap();
  }
}

const cards = addCards();
const demo = setUpDemo(find("demo"), find("demo-start"), () => find("demo-start").focus());
const tell = connectWindows((index) => go(index, state.overview && index === state.index));

/** On small screens the cards on the map would be too small to read. */
function listOnSmallScreens() {
  const list = small.matches || !root.classList.contains("in-3d");
  root.classList.toggle("list", list);
  view.setList?.(list);
}

async function start() {
  for (const slide of slides) slide.tabIndex = -1;
  for (const id of ["backdrop", "contents", "bar"]) find(id).hidden = false;
  find("bar").querySelector('[data-do="fullscreen"]').hidden = !document.fullscreenEnabled;
  state.index = slideOfAddress();
  view = speaker ? new SpeakerView({ panel, slides }) : flat;
  render();
  addEventListener("keydown", onKey);
  addEventListener("click", onClick);
  addEventListener("popstate", () => go(slideOfAddress()));
  addEventListener("hashchange", moveFocus); // the browser drops the focus when an address is typed
  if (speaker) return;
  listenToTouch();
  document.querySelectorAll("[data-chooser]").forEach(setUpChooser);
  setUpForms(find("forms")).catch(() => {}).then(setUpPrinting);
  view = await loadMap();
  listOnSmallScreens();
  small.addEventListener("change", () => {
    listOnSmallScreens();
    render();
  });
  render();
}

start();
