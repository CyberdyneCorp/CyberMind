// Starts the living map and draws it, but only while it moves and can be seen.

import { Scene, WebGLRenderer } from "three";
import { Editing } from "./editing.js";
import { Framing } from "./framing.js";
import { LivingMap } from "./living-map.js";
import { readPalette } from "./palette.js";
import { Pointer } from "./pointer.js";
import { Scroll } from "./scroll.js";
import { mainsOf } from "./outline.js";
import { Change, STEPS, progress } from "./steps.js";

const RATIOS = [2, 1.5, 1];
const SLOW = 1 / 38;
const SWAY = { yaw: 0.11, pitch: 0.07 };
/** Seconds in which the camera moves away from the root at the start. */
const OPENING_TIME = 2;

export class StoryScene {
  #frame = 0;
  #last = 0;
  #position = 0;
  #visible = true;
  #slowFrames = 0;
  #ratio = 0;
  #sway = { yaw: 0, pitch: 0 };
  #stop = new AbortController();
  #observers = [];
  #changed = null;

  /** Texts are measured and drawn with the fonts of the page, so call this after they have loaded. */
  constructor(story, onLost) {
    this.story = story;
    this.canvas = story.querySelector("canvas");
    this.renderer = new WebGLRenderer({ canvas: this.canvas, antialias: true, alpha: true, powerPreference: "low-power" });
    this.scroll = new Scroll(story);
    this.framing = new Framing();
    this.scene = new Scene();
    this.editing = new Editing(story, (...change) => this.#setTopics(...change));
    const anisotropy = Math.min(8, this.renderer.capabilities.getMaxAnisotropy());
    this.map = new LivingMap(this.editing.history.topics, readPalette(story), anisotropy);
    this.scene.add(...this.map.objects);
    this.pointer = new Pointer(this.canvas, this.map, this.framing.camera, {
      onChange: () => this.wake(),
      onMove: (id, parent) => this.editing.move(id, parent),
    });
    this.#listen(onLost);
    this.#resize();
    this.scroll.goToHash();
    this.#position = this.scroll.position;
    this.change = new Change(this.#step);
    this.framing.opening = this.#position < 0.1 ? 1 : 0;
    this.wake();
  }

  /** The step that the reader has scrolled to. */
  get #step() {
    return Math.round(this.scroll.position);
  }

  #listen(onLost) {
    const { signal } = this.#stop;
    const passive = { signal, passive: true };
    window.addEventListener("scroll", () => this.wake(), passive);
    document.addEventListener("visibilitychange", () => this.wake(), { signal });
    this.story.addEventListener("pointermove", (event) => this.#lookAround(event), passive);
    this.canvas.addEventListener("webglcontextlost", onLost, { signal });
    const resizing = new ResizeObserver(() => this.#resize());
    resizing.observe(this.scroll.view);
    const seeing = new IntersectionObserver(([entry]) => {
      this.#visible = entry.isIntersecting;
      this.wake();
    });
    seeing.observe(this.canvas);
    this.#observers.push(resizing, seeing);
  }

  #setTopics(topics, changed, done) {
    this.map.setTopics(topics);
    if (done) this.map.pulse(changed);
    this.#changed = changed;
    this.#measure();
    this.framing.focus = this.map.layouts[STEPS.at(-1).layout].places.get(changed) ?? null;
    this.wake();
  }

  #resize() {
    const { clientWidth: width, clientHeight: height } = this.scroll.view;
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio, RATIOS[this.#ratio]));
    this.renderer.setSize(width, height, false);
    this.size = { width, height };
    this.map.setUpright(width < 900 && height > width);
    this.#measure();
    this.wake();
  }

  #measure() {
    const { width, height } = this.size;
    this.framing.measure(width, height, this.scroll.areas(), this.map.layouts);
  }

  #lookAround({ pointerType, clientX, clientY }) {
    if (pointerType !== "mouse") return;
    this.#sway.yaw = (clientX / this.size.width - 0.5) * 2 * SWAY.yaw;
    this.#sway.pitch = (clientY / this.size.height - 0.5) * 2 * SWAY.pitch;
    this.wake();
  }

  /** Starts drawing, if it has stopped and somebody can see it. */
  wake() {
    if (this.#frame || !this.#visible || document.hidden) return;
    this.#last = 0;
    this.#frame = requestAnimationFrame((now) => this.#draw(now));
  }

  #draw(now) {
    this.#frame = 0;
    const passed = this.#last ? (now - this.#last) / 1000 : 1 / 60;
    const time = Math.min(passed, 1 / 20);
    const moving = this.#advance(time);
    this.renderer.render(this.scene, this.framing.camera);
    this.story.dataset.form = STEPS[this.change.to].id;
    this.story.dataset.moving = moving;
    if (!moving || !this.#visible || document.hidden) return;
    this.#adapt(passed);
    this.#last = now;
    this.#frame = requestAnimationFrame((next) => this.#draw(next));
  }

  #advance(time) {
    const goal = this.scroll.position;
    this.#position += (goal - this.#position) * (1 - Math.exp(-time * 9));
    const travelling = Math.abs(goal - this.#position) > 0.0005;
    if (!travelling) this.#position = goal;
    const swaying = this.#followSway(time);
    this.change.advance(this.#step, time);
    const opening = this.framing.opening > 0;
    this.framing.opening = Math.max(0, this.framing.opening - time / OPENING_TIME);
    const moving = this.map.update(time, this.change, this.#litBranch());
    const turning = this.framing.follow(time);
    this.framing.update(this.#position, this.change);
    this.map.canvas.follow(this.framing.view);
    this.scroll.show(this.change.to);
    return travelling || swaying || opening || turning || moving;
  }

  /** The beam goes from branch to branch while a step is read. In the last step it shows the latest change. */
  #litBranch() {
    const { topics } = this.map;
    const step = this.change.to;
    const mains = mainsOf(topics);
    const changed = topics.find((topic) => topic.id === this.#changed);
    if (step === STEPS.length - 1 && changed) return mains.find(({ id }) => id === changed.id || id === changed.parent)?.id;
    const read = progress(this.#position, step);
    return mains[Math.min(mains.length - 1, Math.floor(read * mains.length))].id;
  }

  #followSway(time) {
    const { sway } = this.framing;
    let away = 0;
    for (const axis of ["yaw", "pitch"]) {
      const rest = this.#sway[axis] - sway[axis];
      sway[axis] += rest * (1 - Math.exp(-time * 5));
      away += Math.abs(rest);
    }
    return away > 0.0005;
  }

  /** Draws fewer pixels when the computer cannot keep up. */
  #adapt(passed) {
    this.#slowFrames = passed > SLOW ? this.#slowFrames + 1 : Math.max(0, this.#slowFrames - 1);
    if (this.#slowFrames < 24 || this.#ratio === RATIOS.length - 1) return;
    this.#slowFrames = 0;
    this.#ratio += 1;
    this.#resize();
  }

  dispose() {
    cancelAnimationFrame(this.#frame);
    this.#visible = false;
    this.#stop.abort();
    this.#observers.forEach((observer) => observer.disconnect());
    this.map.dispose();
    this.renderer.dispose();
  }
}
