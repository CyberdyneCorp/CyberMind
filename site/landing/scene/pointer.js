// Grabbing topics. A mouse grabs at once. A finger has to rest on a topic for a moment, so swiping always scrolls.

import { Raycaster, Vector2 } from "three";
import { ROOT, isLeaf, isMain } from "./outline.js";
import { HELD, THICKNESS } from "./space.js";

const REST = 280;
const SLIP = 9;

export class Pointer {
  #ray = new Raycaster();
  #spot = new Vector2();
  #offset = { x: 0, y: 0 };
  #rest = 0;

  /** `onMove(topicId, newParentId)` is called when a topic is dropped on another main topic. */
  constructor(canvas, map, camera, { onChange, onMove }) {
    this.canvas = canvas;
    this.map = map;
    this.camera = camera;
    this.onChange = onChange;
    this.onMove = onMove;
    this.down = null;
    const listen = (name, handler, options) => canvas.addEventListener(name, handler.bind(this), options);
    listen("pointerdown", this.#press);
    listen("pointermove", this.#track);
    listen("pointerup", this.#release);
    listen("pointercancel", this.#cancel);
    listen("pointerleave", this.#leave);
    listen("touchmove", (event) => this.map.grab && event.preventDefault(), { passive: false });
    listen("contextmenu", (event) => this.down && event.preventDefault());
  }

  #aim(event) {
    const box = this.canvas.getBoundingClientRect();
    this.#spot.set(((event.clientX - box.left) / box.width) * 2 - 1, 1 - ((event.clientY - box.top) / box.height) * 2);
    this.#ray.setFromCamera(this.#spot, this.camera);
  }

  /** Where the pointer meets the plane at height z. */
  #meet(z) {
    const { origin, direction } = this.#ray.ray;
    const distance = (z - origin.z) / direction.z;
    return { x: origin.x + direction.x * distance, y: origin.y + direction.y * distance, distance };
  }

  #topicUnder(except = null) {
    let found = null;
    for (const [id, card] of this.map.cards) {
      const { x, y, distance } = this.#meet(card.z + THICKNESS);
      const inside = Math.abs(x - card.x) < card.w / 2 && Math.abs(y - card.y) < card.h / 2;
      if (inside && id !== except && (!found || distance < found.distance)) found = { id, card, distance };
    }
    return found;
  }

  #press(event) {
    if (!event.isPrimary || event.button !== 0) return;
    this.#aim(event);
    const found = this.#topicUnder();
    if (!found) return;
    this.down = { x: event.clientX, y: event.clientY, pointer: event.pointerId, found };
    if (event.pointerType === "mouse") this.#grab();
    else this.#rest = setTimeout(() => this.#grab(), REST);
  }

  #grab() {
    const { found, pointer } = this.down;
    const { x, y } = this.#meet(found.card.z + THICKNESS);
    this.#offset = { x: found.card.x - x, y: found.card.y - y };
    this.map.grab = { id: found.id, x: found.card.x, y: found.card.y };
    this.map.raisedId = null;
    this.canvas.setPointerCapture(pointer);
    this.canvas.style.cursor = "grabbing";
    this.onChange();
  }

  #track(event) {
    this.#aim(event);
    if (this.map.grab) this.#drag();
    else if (this.down) this.#slip(event);
    else if (event.pointerType === "mouse") this.#hover();
  }

  #drag() {
    const { x, y } = this.#meet(HELD + THICKNESS);
    this.map.grab.x = x + this.#offset.x;
    this.map.grab.y = y + this.#offset.y;
    this.map.raisedId = this.#dropTarget();
    this.onChange();
  }

  /** A finger that moves before the topic is grabbed wants to scroll. */
  #slip(event) {
    if (Math.hypot(event.clientX - this.down.x, event.clientY - this.down.y) > SLIP) this.#cancel();
  }

  #hover() {
    const id = this.#topicUnder()?.id ?? null;
    if (id === this.map.raisedId) return;
    this.map.raisedId = id;
    this.canvas.style.cursor = id === null ? "" : "grab";
    this.onChange();
  }

  /** Leaves can go to another main topic. */
  #dropTarget() {
    const held = this.map.cards.get(this.map.grab.id).topic;
    if (!isLeaf(held)) return null;
    const under = this.#topicUnder(held.id)?.card.topic;
    if (!under || under.id === ROOT) return null;
    const parent = isMain(under) ? under.id : under.parent;
    return parent === held.parent ? null : parent;
  }

  #release() {
    const { grab, raisedId } = this.map;
    this.#cancel();
    if (grab && raisedId !== null) this.onMove(grab.id, raisedId);
  }

  #cancel() {
    clearTimeout(this.#rest);
    this.down = null;
    this.map.grab = null;
    this.map.raisedId = null;
    this.canvas.style.cursor = "";
    this.onChange();
  }

  #leave() {
    if (!this.map.grab) this.#cancel();
  }
}
