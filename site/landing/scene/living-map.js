// The map in space: turns the outline into cards and connectors, and moves them between two forms.

import { Canvas } from "./canvas.js";
import { Cards } from "./cards.js";
import { Connectors } from "./connectors.js";
import { Labels, SLOTS } from "./labels.js";
import { layOut } from "./layouts.js";
import { ROOT, isLeaf, mainsOf } from "./outline.js";
import { route } from "./routes.js";
import { BACKBONE, HELD, THICKNESS } from "./space.js";
import { STEPS, mix } from "./steps.js";
import { TopicCard } from "./topic-card.js";

const LINE_RADIUS = { root: 2.2, main: 1.8, leaf: 1.25 };
/** How much further in front each branch travels than the one before it. */
const LANE = 34;
/** Seconds that a pulse of light needs for one connector. */
const PULSE_TIME = 0.45;
const DARK = -9;
const MAX_STEP = 1 / 120;
const levelOf = (topic) => (topic.id === ROOT ? 0 : isLeaf(topic) ? 2 : 1);
const ARRIVED = 0.004;

export class LivingMap {
  #cards = new Map();
  #free = Array.from({ length: SLOTS }, (_, slot) => SLOTS - 1 - slot);
  #sizes = new Map();
  #written = new Map();
  #lanes = new Map();
  #pulse = null;
  #upright = false;

  constructor(topics, palette, anisotropy) {
    this.palette = palette;
    this.labels = new Labels(anisotropy);
    this.slabs = new Cards(SLOTS, this.labels, palette.shadow);
    this.connectors = new Connectors(SLOTS + 1);
    this.canvas = new Canvas(palette);
    this.objects = [this.canvas, this.connectors, this.slabs];
    this.grab = null;
    this.raisedId = null;
    this.setTopics(topics);
  }

  /** Takes a new outline. New topics grow out of their parent, missing ones shrink. */
  setTopics(topics) {
    const first = this.#cards.size === 0;
    this.topics = topics;
    topics.forEach((topic) => this.#measure(topic));
    this.layouts = layOut(topics, this.#sizes, this.#upright);
    this.#lanes = new Map([ROOT, ...mainsOf(topics).map((main) => main.id)].map((id, lane) => [id, lane]));
    topics.forEach((topic) => this.#ensureCard(topic, first ? this.#entrance(topic) : 0));
    const kept = new Set(topics.map((topic) => topic.id));
    for (const [id, card] of this.#cards) card.leaving = !kept.has(id);
  }

  /** At the start one branch grows after the other. Seconds until a topic appears. */
  #entrance(topic) {
    const lane = this.#lanes.get(this.#branchOf(topic));
    return 0.1 + lane * 0.17 + (isLeaf(topic) ? 0.16 : 0);
  }

  /** Narrow forms for screens that are higher than wide. */
  setUpright(upright) {
    if (upright === this.#upright) return;
    this.#upright = upright;
    this.layouts = layOut(this.topics, this.#sizes, upright);
  }

  #measure(topic) {
    const level = levelOf(topic);
    const measure = (text) => this.labels.measure(text, level);
    this.#sizes.set(topic.id, { title: measure(topic.title), member: measure(topic.member) });
  }

  #ensureCard(topic, delay) {
    let card = this.#cards.get(topic.id);
    if (!card) {
      const parent = this.#cards.get(topic.parent);
      const [w, h] = this.#sizes.get(topic.id).title;
      const from = parent ?? { x: 0, y: 0, z: 0 };
      card = new TopicCard(this.#free.pop(), { x: from.x, y: from.y, z: from.z - 20, w, h }, delay);
      this.#cards.set(topic.id, card);
    }
    card.topic = topic;
    const text = `${topic.title}\n${topic.member}\n${levelOf(topic)}`;
    if (this.#written.get(card.slot) === text) return;
    this.#written.set(card.slot, text);
    this.labels.write(card.slot, topic.title, topic.member, levelOf(topic));
  }

  /** Lets a pulse of light run from the root to a topic. */
  pulse(id) {
    this.#pulse = { topic: this.topics.find((topic) => topic.id === id), passed: 0 };
  }

  /**
   * Moves everything for `time` seconds. `lit` is the main topic in the beam of light, or undefined. Returns whether
   * something is still moving.
   */
  update(time, change, lit) {
    const stage = { from: STEPS[change.from], to: STEPS[change.to], change };
    this.topics.forEach((topic) => this.#aim(topic, stage));
    const steps = Math.max(1, Math.ceil(time / MAX_STEP));
    let moving = change.running;
    for (const [id, card] of this.#cards) {
      if (card.delay > 0) card.waitAt(this.#cards.get(card.topic.parent));
      for (let step = 0; step < steps; step += 1) moving = card.move(time / steps, this.grab?.id === id) || moving;
      const colors = this.palette.card(card.topic);
      const share = 1 - Math.exp(-time * 7);
      card.paint(colors, share);
      card.shine(this.#branchOf(card.topic) === lit, share);
      moving ||= Math.abs(colors.line[0] - card.colors.line[0]) > ARRIVED;
      this.#removeWhenGone(id, card);
    }
    moving = this.#runPulse(time) || moving;
    this.#draw(stage);
    return this.#turnBeam(lit, time) || moving;
  }

  #branchOf(topic) {
    return isLeaf(topic) ? topic.parent : topic.id;
  }

  #turnBeam(lit, time) {
    const target = this.#cards.get(lit);
    return Boolean(target) && this.canvas.shine(this.#cards.get(ROOT), target, time);
  }

  #runPulse(time) {
    if (!this.#pulse) return false;
    this.#pulse.passed += time / PULSE_TIME;
    if (this.#pulse.passed > 2.5) this.#pulse = null;
    return true;
  }

  /** Where the light is on the connector to a topic. It passes the main topic first and then its subtopic. */
  #pulseOn(topic) {
    if (!this.#pulse) return DARK;
    const { topic: goal, passed } = this.#pulse;
    if (topic.id === goal.parent) return passed * 1.4 - 0.2;
    if (topic.id !== goal.id) return DARK;
    return (passed - (isLeaf(goal) ? 1 : 0)) * 1.4 - 0.2;
  }

  #aim(topic, { from, to, change }) {
    const card = this.#cards.get(topic.id);
    const start = this.layouts[from.layout].places.get(topic.id);
    const end = this.layouts[to.layout].places.get(topic.id);
    const lane = this.#lanes.get(this.#branchOf(topic));
    // A branch travels as one group: its topics leave and arrive together, at a height of their own.
    const amount = change.amount(lane / this.#lanes.size);
    for (const axis of ["x", "y", "z", "w", "h"]) card.target[axis] = mix(start[axis], end[axis], amount);
    card.home = { x: card.target.x, y: card.target.y };
    const lift = from.layout === to.layout ? 0 : lane * LANE;
    card.target.z += lift * Math.sin(Math.PI * amount) + (this.raisedId === topic.id ? 14 : 0);
    card.r = mix(start.r, end.r, amount);
    card.swap = mix(Number(from.layout === "class-diagram"), Number(to.layout === "class-diagram"), amount);
    card.between = { start, end, amount };
    if (this.grab) this.#follow(topic, card);
  }

  /** While a topic is held, its relatives follow a part of the way. */
  #follow(topic, card) {
    const { id, x, y } = this.grab;
    if (topic.id === id) {
      Object.assign(card.target, { x, y, z: HELD });
      return;
    }
    const held = this.#cards.get(id);
    const { home } = held;
    const share = this.#kinship(topic, held.topic);
    const reach = (value) => 160 * Math.tanh(value / 220);
    card.target.x += reach(x - home.x) * share;
    card.target.y += reach(y - home.y) * share;
  }

  #kinship(topic, held) {
    if (topic.parent === held.id) return 0.85;
    if (topic.id === held.parent) return 0.3;
    return topic.parent === held.parent ? 0.16 : 0.05;
  }

  #removeWhenGone(id, card) {
    if (!card.gone) return;
    this.#cards.delete(id);
    this.#written.delete(card.slot);
    this.#free.push(card.slot);
  }

  #draw(stage) {
    let index = 0;
    for (const card of this.#cards.values()) {
      const { fill, edge, text } = card.colors;
      const cells = [...this.labels.center(card.slot * 2), ...this.labels.center(card.slot * 2 + 1)];
      this.slabs.set(index, {
        place: [card.x, card.y, card.z],
        shape: [card.w, card.h, Math.min(card.r, card.h / 2), card.scale],
        lean: card.lean,
        fill,
        edge,
        text,
        cells,
        swap: card.swap,
        lit: card.lit,
      });
      index += 1;
    }
    this.slabs.flush(index);
    this.#drawConnectors(stage);
  }

  #drawConnectors(stage) {
    const previous = new Map(mainsOf(this.topics).map((main, index, all) => [main.id, all[index - 1]?.id]));
    let index = 0;
    for (const card of this.#cards.values()) {
      const parent = this.#cards.get(card.topic.parent);
      if (!parent) continue;
      this.#drawConnector(index, card, parent, this.#cards.get(previous.get(card.topic.id)));
      index += 1;
    }
    this.#drawSpine(index, stage);
    this.connectors.flush(index + 1);
  }

  #drawConnector(index, card, parent, before) {
    const { start, end, amount } = card.between;
    const curve = route(start.route, end.route, amount, inside(parent), inside(card), before && inside(before));
    const visible = mix(Number(start.route !== "none"), Number(end.route !== "none"), amount) * Math.min(1, card.scale);
    const thick = isLeaf(card.topic) ? LINE_RADIUS.leaf : LINE_RADIUS.main;
    const mark = (name) => mix(Number(start.end === name), Number(end.end === name), amount) * card.scale;
    this.connectors.set(index, curve, {
      color: card.colors.line,
      radius: thick * visible,
      marks: { arrow: mark("arrow"), diamond: mark("diamond") },
      pulse: this.#pulseOn(card.topic),
    });
  }

  /** The backbone of the fishbone. In other forms it has no length. */
  #drawSpine(index, { from, to, change }) {
    const root = this.#cards.get(ROOT);
    const start = root.x + root.w / 2;
    const reach = (step) => this.layouts[step.layout].spine ?? start;
    // It comes with the first branch and goes with the last one, which still hangs on it.
    const amount = change.amount(from.layout === "fishbone" ? 1 : 0);
    const end = start + (mix(reach(from), reach(to), amount) - start) * root.scale;
    const shown = mix(Number(from.layout === "fishbone"), Number(to.layout === "fishbone"), amount);
    const at = (t) => [start + (end - start) * t, root.y, BACKBONE];
    const curve = [...at(0), ...at(1 / 3), ...at(2 / 3), ...at(1)];
    const radius = LINE_RADIUS.root * shown;
    this.connectors.set(index, curve, { color: root.colors.line, radius, marks: { arrow: 0, diamond: 0 }, pulse: DARK });
  }

  /** The cards for finding what is under the pointer. */
  get cards() {
    return this.#cards;
  }

  dispose() {
    this.canvas.dispose();
    this.labels.dispose();
    this.slabs.dispose();
    this.connectors.dispose();
  }
}

/** Connectors end in the middle of the thickness of a card. */
const inside = ({ x, y, z, w, h }) => ({ x, y, z: z + THICKNESS / 2, w, h });
