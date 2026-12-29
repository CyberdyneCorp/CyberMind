// The form of the last step: a thought grows while it is typed, and every change can be undone.

import { History, ROOT, addTopic, mainsOf, moveTopic, startOutline } from "./outline.js";

const MOST = 12;
const NEW_BRANCH = String(ROOT);

export class Editing {
  #nextId;
  #first;

  /** `onTopics` is called with every new outline, the topic that changed, and whether it is done or still typed. */
  constructor(story, onTopics) {
    this.history = new History(startOutline());
    this.#first = this.history.topics.length;
    this.#nextId = this.#first;
    this.onTopics = onTopics;
    const find = (selector) => story.querySelector(selector);
    this.form = find(".thought");
    this.input = find("#thought-text");
    this.parent = find("#thought-parent");
    this.undoButton = find(".undo");
    this.redoButton = find(".redo");
    this.status = find(".status");
    this.outline = find(".map-text");
    this.form.addEventListener("submit", (event) => this.#submit(event));
    this.input.addEventListener("input", () => this.#preview());
    this.parent.addEventListener("change", () => this.#preview());
    this.undoButton.addEventListener("click", () => this.#travel("undo", "Undone."));
    this.redoButton.addEventListener("click", () => this.#travel("redo", "Done again."));
    this.#refresh();
    find(".thought fieldset").disabled = false;
  }

  get #draft() {
    const title = this.input.value.trim();
    if (!title || this.#isFull) return this.history.topics;
    return addTopic(this.history.topics, this.#nextId, title, Number(this.parent.value));
  }

  get #isFull() {
    return this.history.topics.length >= this.#first + MOST;
  }

  #preview() {
    this.onTopics(this.#draft, this.#nextId, false);
  }

  #submit(event) {
    event.preventDefault();
    if (this.#isFull) {
      this.status.textContent = "This page stops at 12 new topics. The app does not.";
      return;
    }
    const topics = this.#draft;
    if (topics === this.history.topics) return;
    const title = topics.at(-1).title;
    this.#commit(topics, this.#nextId, `Added “${title}”. Scroll back up: it is in every form.`);
    this.#nextId += 1;
    this.input.value = "";
  }

  move(id, parent) {
    const name = (each) => this.history.topics.find((topic) => topic.id === each).title;
    if (id >= this.#nextId) return;
    this.#commit(moveTopic(this.history.topics, id, parent), id, `Moved “${name(id)}” to “${name(parent)}”.`);
  }

  #commit(topics, changed, message) {
    this.history.commit(topics);
    this.status.textContent = message;
    this.onTopics(topics, changed, true);
    this.#refresh();
  }

  #travel(direction, message) {
    this.history[direction]();
    this.status.textContent = message;
    this.#refresh();
    this.#preview();
  }

  #refresh() {
    this.undoButton.disabled = !this.history.canUndo;
    this.redoButton.disabled = !this.history.canRedo;
    this.#listParents();
    this.outline.replaceChildren(outlineList(this.history.topics, null));
  }

  #listParents() {
    const chosen = this.parent.value;
    const options = mainsOf(this.history.topics).map(({ id, title }) => new Option(title, id));
    this.parent.replaceChildren(new Option("a new branch", NEW_BRANCH), ...options);
    const stillThere = options.some((option) => option.value === chosen);
    this.parent.value = stillThere ? chosen : NEW_BRANCH;
  }
}

/** The map as nested lists, for those who do not see the picture. */
function outlineList(topics, parent) {
  const list = document.createElement("ul");
  for (const topic of topics.filter((each) => each.parent === parent)) {
    const item = document.createElement("li");
    item.append(topic.title);
    if (topics.some((each) => each.parent === topic.id)) item.append(outlineList(topics, topic.id));
    list.append(item);
  }
  return list;
}
