// The camera. Every step begins with the whole map in the free part of the screen. Where that makes the texts small, the
// camera then moves in and travels along the map.

import { PerspectiveCamera, Vector3 } from "three";
import { isLow } from "./scroll.js";
import { STEPS, mix, progress, smooth } from "./steps.js";

const FIELD = 26;
const HALF = Math.tan((FIELD * Math.PI) / 360);
const LARGEST = 1.5;
/** Without another limit the whole map is shown, also when its texts get small. */
const LOWEST = 0.1;
/** The parts of a step in which the camera moves in and travels along the map. In the middle it still sees all. */
const MOVE_IN = [0.56, 0.74];
const TRAVEL = [0.66, 1];
const during = ([start, end], read) => smooth((read - start) / (end - start));
/** How near to the root the first picture begins. */
const OPENING = 0.4;

export class Framing {
  #frames = [];
  #corner = new Vector3();

  /** Where the reader works in the last step, as { x, y }, or null. There the camera looks when not all fits. */
  focus = null;
  #look = { x: 0, y: 0 };
  /** 1 while the camera is still close to the root at the start, then falling to 0. */
  opening = 0;

  constructor() {
    this.camera = new PerspectiveCamera(FIELD, 1, 10, 9000);
    this.sway = { yaw: 0, pitch: 0 };
  }

  /** `areas` is the free part of the screen for each step: { left, top, width, height } in pixels. */
  measure(width, height, areas, layouts) {
    this.size = { width, height };
    this.camera.aspect = width / height;
    const room = isLow(this.size) ? "low" : width < 700 ? "narrow" : "wide";
    this.#frames = STEPS.map((step, index) => this.#frame(step, areas[index], layouts[step.layout], room));
  }

  #frame(step, area, layout, room) {
    const at = (scale) => this.size.height / (2 * HALF * scale);
    const whole = Math.max(at(LARGEST), this.#fit(step, area, layout));
    const near = Math.min(at(step.closest[room] ?? LOWEST), whole);
    return { ...step, whole: this.#viewFrom(whole, step, area, layout), near: this.#viewFrom(near, step, area, layout) };
  }

  /** What the camera needs to see the map from a distance. x and y are the ends of its way along the map. */
  #viewFrom(distance, step, area, layout) {
    const { width, height } = this.size;
    const { bounds } = layout;
    const { offX, offY, ...seen } = this.#outline(step, layout, distance);
    const unitsPerPixel = (2 * HALF * distance) / height;
    // Where a side of the map is longer than the screen, the camera keeps its edges at the edges of the free area.
    const travel = (low, high, pixels, turn) => {
      const visible = (pixels * unitsPerPixel) / Math.cos(turn);
      const over = Math.max(0, high - low - visible) / 2;
      const middle = (low + high) / 2;
      return [middle - over, middle + over];
    };
    return {
      distance,
      x: travel(bounds.left, bounds.right, area.width, step.yaw),
      y: travel(bounds.bottom, bounds.top, area.height, step.pitch),
      shiftX: width / 2 - (area.left + area.width / 2) + (seen.width > area.width + 1 ? 0 : offX),
      shiftY: height / 2 - (area.top + area.height / 2) + offY,
    };
  }

  /** The smallest distance from which the whole map is as small as the area. */
  #fit(step, area, layout) {
    let near = 100;
    let far = 8000;
    for (let round = 0; round < 16; round += 1) {
      const distance = (near + far) / 2;
      const { width, height } = this.#outline(step, layout, distance);
      if (width <= area.width && height <= area.height) far = distance;
      else near = distance;
    }
    return far;
  }

  /** How the map looks from a distance: its size in pixels and how far its middle is from that of the picture. */
  #outline(step, { places, bounds }, distance) {
    this.#place((bounds.left + bounds.right) / 2, (bounds.bottom + bounds.top) / 2, step.yaw, step.pitch, distance);
    this.camera.clearViewOffset();
    this.camera.updateMatrixWorld();
    const low = [Infinity, Infinity];
    const high = [-Infinity, -Infinity];
    for (const { x, y, z, w, h } of places.values()) {
      for (const corner of [-1, 1]) {
        const { x: across, y: up } = this.#corner.set(x + (corner * w) / 2, y + (corner * h) / 2, z).project(this.camera);
        [across, up].forEach((value, axis) => {
          low[axis] = Math.min(low[axis], value);
          high[axis] = Math.max(high[axis], value);
        });
      }
    }
    const { width, height } = this.size;
    return {
      width: ((high[0] - low[0]) * width) / 2,
      height: ((high[1] - low[1]) * height) / 2,
      offX: ((high[0] + low[0]) * width) / 4,
      offY: (-(high[1] + low[1]) * height) / 4,
    };
  }

  #place(x, y, yaw, pitch, distance) {
    const flat = Math.cos(pitch) * distance;
    this.camera.position.set(x + Math.sin(yaw) * flat, y + Math.sin(pitch) * distance, Math.cos(yaw) * flat);
    this.camera.lookAt(x, y, 0);
  }

  /** Turns towards the focus. Returns whether the camera is still turning. */
  follow(time) {
    const { x: across, y: up } = this.#frames.at(-1).near;
    const reach = (value, [low, high]) => Math.min(high, Math.max(low, value)) - (low + high) / 2;
    const goal = this.focus ? { x: reach(this.focus.x, across), y: reach(this.focus.y, up) } : { x: 0, y: 0 };
    const share = 1 - Math.exp(-time * 4);
    this.#look.x += (goal.x - this.#look.x) * share;
    this.#look.y += (goal.y - this.#look.y) * share;
    return Math.abs(goal.x - this.#look.x) + Math.abs(goal.y - this.#look.y) > 0.2;
  }

  update(position, { from, to, turn }) {
    const amount = smooth(turn);
    const [a, b] = [this.#at(from, position), this.#at(to, position)];
    const near = smooth(this.opening);
    const value = (name) => mix(a[name], b[name], amount);
    // Half way the camera steps back a little, so the whole change is in view.
    const back = 1 + 0.12 * Math.sin(Math.PI * amount) * Number(from !== to);
    const distance = value("distance") * back * (1 - OPENING * near);
    const [x, y] = [value("x") * (1 - near), value("y") * (1 - near)];
    this.#place(x, y, value("yaw") + this.sway.yaw + 0.35 * near, value("pitch") + this.sway.pitch, distance);
    const { width, height } = this.size;
    this.camera.setViewOffset(width, height, value("shiftX"), value("shiftY"), width, height);
    this.camera.updateMatrixWorld();
    /** Where the camera looks and how far it sees, for the light on the canvas. */
    this.view = { x, y, reach: distance * HALF * Math.max(1.5, this.camera.aspect) * 1.05 };
  }

  #at(index, position) {
    const { whole, near, pan, yaw, pitch } = this.#frames[index];
    const read = progress(position, index);
    const [closer, along] = [during(MOVE_IN, read), mix(...pan, during(TRAVEL, read))];
    const last = index === STEPS.length - 1;
    const between = (name) => mix(whole[name], near[name], closer);
    return {
      yaw,
      pitch,
      distance: between("distance"),
      shiftX: between("shiftX"),
      shiftY: between("shiftY"),
      x: mix(mix(...whole.x, 0.5), mix(...near.x, along), closer) + (last ? this.#look.x : 0),
      y: mix(mix(...whole.y, 0.5), mix(...near.y, 1 - along), closer) + (last ? this.#look.y : 0),
    };
  }
}
