// One card and its movement. Place and size follow their targets like weights on springs.

const STIFF = 130;
const DAMPING = 15;
const GRABBED = { stiff: 900, damping: 55 };
const AXES = ["x", "y", "z", "w", "h"];
/** Sizes must not swing past their target, or cards would look like rubber. */
const damping = (axis, base) => (axis === "w" || axis === "h" ? 2 * Math.sqrt(STIFF) : base);

export class TopicCard {
  constructor(slot, from, delay) {
    this.slot = slot;
    this.delay = delay;
    this.scale = 0;
    this.growth = 0;
    this.leaving = false;
    this.r = 8;
    this.swap = 0;
    this.lit = 0;
    this.speed = Object.fromEntries(AXES.map((axis) => [axis, 0]));
    for (const axis of AXES) this[axis] = from[axis];
    this.target = { ...from };
    this.colors = null;
  }

  /** A topic grows out of its parent, wherever that is by then. */
  waitAt(parent) {
    if (!parent) return;
    this.x = parent.x;
    this.y = parent.y;
    this.z = parent.z - 20;
  }

  /** Moves for `time` seconds. Returns whether the card is still moving. */
  move(time, grabbed) {
    if (this.delay > 0) {
      this.delay -= time;
      return true;
    }
    const { stiff, damping: base } = grabbed ? GRABBED : { stiff: STIFF, damping: DAMPING };
    let energy = this.#grow(time);
    for (const axis of AXES) {
      const away = this.target[axis] - this[axis];
      this.speed[axis] += (away * stiff - this.speed[axis] * damping(axis, base)) * time;
      this[axis] += this.speed[axis] * time;
      energy += Math.abs(away) + Math.abs(this.speed[axis]);
    }
    return energy > 0.2;
  }

  #grow(time) {
    const away = (this.leaving ? 0 : 1) - this.scale;
    this.growth += (away * 190 - this.growth * 19) * time;
    this.scale = Math.max(0, this.scale + this.growth * time);
    return (Math.abs(away) + Math.abs(this.growth)) * 100;
  }

  /** Lets the colours follow, for topics that change their branch. */
  paint(colors, amount) {
    if (!this.colors) {
      this.colors = structuredClone(colors);
      return;
    }
    for (const [name, color] of Object.entries(colors)) {
      color.forEach((value, index) => {
        this.colors[name][index] += (value - this.colors[name][index]) * amount;
      });
    }
  }

  /** Brightens the card while its branch is in the beam. */
  shine(lit, amount) {
    this.lit += (Number(lit) - this.lit) * amount;
  }

  get gone() {
    return this.leaving && this.scale < 0.01;
  }

  /** Cards lean into their movement, as paper does. */
  get lean() {
    const limit = (value) => Math.max(-0.3, Math.min(0.3, value));
    return [limit(-this.speed.x * 0.00035), limit(-this.speed.y * 0.00035)];
  }
}
