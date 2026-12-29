// What the reader passes while scrolling: the form of the map, and from where the camera sees it.
//
// yaw, pitch   turn of the camera in radians; negative pitch looks up from below
// beside       the map stands beside the text where there is room, otherwise it is below
// closest      the size to which the camera comes near, 1 is that of the app. Every step begins with the whole map.
//              Where that is smaller, the camera then moves in and travels along the map; `pan` says from where to
//              where, 0 is the left end and 1 the right one

export const STEPS = [
  { id: "mind-map", layout: "mind-map", yaw: 0.24, pitch: -0.34, pan: [0.5, 1], closest: { wide: 0.7, narrow: 0.5 } },
  { id: "org-chart", layout: "org-chart", yaw: -0.2, pitch: -0.42, pan: [0, 1], closest: { wide: 0.8, narrow: 0.75 } },
  { id: "fishbone", layout: "fishbone", yaw: 0.34, pitch: -0.2, pan: [0, 1], closest: { wide: 0.95, narrow: 0.75 } },
  { id: "timeline", layout: "timeline", yaw: -0.42, pitch: -0.24, pan: [0, 1], closest: { wide: 0.95, narrow: 0.75 } },
  { id: "flowchart", layout: "flowchart", beside: true, yaw: 0.3, pitch: -0.14, pan: [0, 1], closest: { wide: 0.6, narrow: 0.5 } },
  { id: "class-diagram", layout: "class-diagram", beside: true, yaw: -0.3, pitch: -0.18, pan: [0, 1], closest: { wide: 0.6, narrow: 0.6 } },
  // Here topics are dragged, so the whole map stays in view.
  { id: "your-turn", layout: "mind-map", yaw: 0, pitch: -0.2, pan: [0.5, 0.5], closest: {} },
];

export const mix = (from, to, amount) => from + (to - from) * amount;
export const clamp01 = (value) => Math.min(1, Math.max(0, value));
export const smooth = (value) => {
  const t = clamp01(value);
  return t * t * (3 - 2 * t);
};

/** How much of a step has been read, from 0 to 1, at a position on the way: 0 is the first step, 1 the second. */
export function progress(position, step) {
  const start = Math.max(0, step - 0.5);
  const end = Math.min(STEPS.length - 1, step + 0.5);
  return clamp01((position - start) / (end - start));
}

/** Seconds that one branch needs to move to its next place, and that pass from the first branch to the last. */
const MOVE = 0.6;
const SPREAD = 0.36;

/**
 * The change from one form to the next. Scrolling chooses the form, but time plays the change, so the map never
 * rests half way.
 */
export class Change {
  #passed = MOVE + SPREAD;

  constructor(step) {
    this.from = this.to = step;
  }

  get running() {
    return this.#passed < MOVE + SPREAD;
  }

  /** How far the whole change is, from 0 to 1. */
  get turn() {
    return this.#passed / (MOVE + SPREAD);
  }

  /** Goes on for `time` seconds. A new goal has to wait until the last one is reached. */
  advance(goal, time) {
    if (this.running) this.#passed = Math.min(MOVE + SPREAD, this.#passed + time);
    else if (goal !== this.to) {
      this.from = this.to;
      this.to = goal;
      this.#passed = 0;
    }
  }

  /** How far a branch is, from 0 to 1. `order` is 0 for the first branch and 1 for the last. */
  amount(order) {
    return smooth((this.#passed - SPREAD * order) / MOVE);
  }
}
