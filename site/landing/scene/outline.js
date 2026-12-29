// The map as data: a list of topics in reading order, never changed in place, and a history of such lists.

const START = [
  ["Restore the lighthouse", null, "Lighthouse"],
  ["Survey", 0, "Survey"],
  ["Masonry", 1, "+masonry Grade"],
  ["Lantern room", 1, "+lantern_room Grade"],
  ["Stairs", 1, "+stairs Grade"],
  ["Lens", 0, "Lens"],
  ["Clean the prisms", 5, "+clean_prisms()"],
  ["Fix the clockwork", 5, "+fix_clockwork()"],
  ["Tower", 0, "Tower"],
  ["Repoint the stone", 8, "+repoint()"],
  ["Paint the bands", 8, "+paint_bands()"],
  ["New door", 8, "+door Door"],
  ["Power", 0, "Power"],
  ["Solar panels", 12, "+solar_panels int"],
  ["Batteries", 12, "+batteries int"],
  ["Open day", 0, "OpenDay"],
  ["Tours", 15, "+tours int"],
  ["Guide book", 15, "+guide_book String"],
  ["Boat times", 15, "+boat_times List"],
];

export const ROOT = 0;
const COLORS = 5;
const words = (title) => title.match(/[\p{L}\p{N}]+/gu) ?? ["Topic"];

/** The name of a topic in the class diagram. */
function memberName(title, isMain) {
  if (!isMain) return `+${words(title).join("_").toLowerCase()}()`;
  return words(title)
    .map((word) => word[0].toUpperCase() + word.slice(1))
    .join("");
}

export function startOutline() {
  let color = -1;
  return START.map(([title, parent, member], id) => {
    if (parent === ROOT) color += 1;
    return { id, title, parent, member, color: parent === null ? null : color };
  });
}

export const childrenOf = (topics, id) => topics.filter((topic) => topic.parent === id);
export const mainsOf = (topics) => childrenOf(topics, ROOT);
export const isMain = (topic) => topic.parent === ROOT;
export const isLeaf = (topic) => topic.parent !== null && topic.parent !== ROOT;

export function addTopic(topics, id, title, parent) {
  const main = parent === ROOT;
  const color = main ? mainsOf(topics).length % COLORS : topics.find((topic) => topic.id === parent).color;
  return [...topics, { id, title, parent, member: memberName(title, main), color }];
}

/** Moves a topic without subtopics to the end of another main topic. */
export function moveTopic(topics, id, parent) {
  const { color } = topics.find((topic) => topic.id === parent);
  const topic = topics.find((each) => each.id === id);
  return [...topics.filter((each) => each !== topic), { ...topic, parent, color }];
}

export class History {
  #past = [];
  #future = [];

  constructor(topics) {
    this.topics = topics;
  }

  get canUndo() {
    return this.#past.length > 0;
  }

  get canRedo() {
    return this.#future.length > 0;
  }

  commit(topics) {
    this.#past.push(this.topics);
    this.#future = [];
    this.topics = topics;
  }

  undo() {
    this.#step(this.#past, this.#future);
  }

  redo() {
    this.#step(this.#future, this.#past);
  }

  #step(from, to) {
    if (!from.length) return;
    to.push(this.topics);
    this.topics = from.pop();
  }
}
