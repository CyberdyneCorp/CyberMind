// The talk as a map in space. three.js draws plates, connectors and the flight. The text is always HTML: every
// frame puts slides, cards and labels exactly on their plates, so it stays sharp and can be read by everyone.

import * as THREE from "three";
import { Line2 } from "three/addons/lines/Line2.js";
import { LineGeometry } from "three/addons/lines/LineGeometry.js";
import { LineMaterial } from "three/addons/lines/LineMaterial.js";
import { BRANCHES, BRANCH_SIZE, FOLDED_HEIGHT, FOLDED_UPRIGHT, PLACES, ROOT_SIZE, SLIDE_SIZE, connectors, curve } from "./layout.js";

const HEIGHT = 10; // of a slide, in units of the scene; its width follows the window
const THICKNESS = 0.45;
const FIELD = 45;
const CARD_WIDTH = 320; // pixels before projection
const LABEL_WIDTH = 280;

const tangent = Math.tan(THREE.MathUtils.degToRad(FIELD / 2));
const ease = (t) => (t < 0.5 ? 4 * t ** 3 : 1 - (2 - 2 * t) ** 3 / 2);
const cssColor = (element, name) => new THREE.Color(getComputedStyle(element).getPropertyValue(name).trim());

function roundedRectangle(width, height, radius) {
  const [x, y] = [width / 2, height / 2];
  const shape = new THREE.Shape();
  shape.moveTo(-x + radius, -y);
  shape.lineTo(x - radius, -y).absarc(x - radius, -y + radius, radius, -Math.PI / 2, 0);
  shape.lineTo(x, y - radius).absarc(x - radius, y - radius, radius, 0, Math.PI / 2);
  shape.lineTo(-x + radius, y).absarc(-x + radius, y - radius, radius, Math.PI / 2, Math.PI);
  shape.lineTo(-x, -y + radius).absarc(-x + radius, -y + radius, radius, Math.PI, 1.5 * Math.PI);
  return shape;
}

export class Map3d {
  constructor({ backdrop, canvas, slides, cards, labels, index }) {
    Object.assign(this, { backdrop, canvas, slides, cards });
    this.renderer = new THREE.WebGLRenderer({ canvas, antialias: true });
    this.camera = new THREE.PerspectiveCamera(FIELD, 1, 0.5, 2000);
    this.scene = new THREE.Scene();
    this.labels = BRANCHES.map(({ title }, index) => {
      const label = document.createElement("span");
      label.textContent = title;
      label.style.background = `var(--stage-${index + 1})`;
      labels.append(label);
      return label;
    });
    this.rootLabel = document.createElement("span");
    this.rootLabel.className = "root";
    this.rootLabel.textContent = "CyberMind";
    labels.append(this.rootLabel);
    this.index = index;
    this.previous = null;
    this.overview = false;
    this.reduced = matchMedia("(prefers-reduced-motion: reduce)");
    matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => this.rebuild());
    addEventListener("resize", () => this.rebuild());
    this.rebuild();
  }

  // Building

  rebuild() {
    if (matchMedia("print").matches) return; // pages of a PDF have other sizes and no map
    this.measure();
    this.clear();
    this.colors = {
      stage: cssColor(this.backdrop, "--stage"),
      ground: new THREE.Color(getComputedStyle(this.slides[1]).backgroundColor),
      branches: BRANCHES.map((_, i) => cssColor(this.backdrop, `--stage-${i + 1}`)),
    };
    this.scene.background = this.colors.stage;
    this.plates = PLACES.map((place) => this.addPlate(place, place.branch === null ? ROOT_SIZE : SLIDE_SIZE));
    this.branches = BRANCHES.map((place, branch) => this.addPlate({ ...place, branch }, BRANCH_SIZE));
    this.lines = connectors().map((connector) => this.addLine(connector));
    this.sizeCards();
    this.folded = this.fold();
    this.opened = null;
    this.jump();
  }

  measure() {
    const slide = this.slides[1];
    slide.style.display = "";
    this.window = { width: innerWidth, height: innerHeight };
    this.panel = { x: slide.offsetLeft, y: slide.offsetTop, width: slide.offsetWidth, height: slide.offsetHeight };
    this.unit = HEIGHT / this.panel.height;
    this.width = this.panel.width * this.unit;
    this.radius = this.width * 5; // of the wall that the map is on, so its sides turn towards the viewer
    this.renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
    this.renderer.setSize(innerWidth, innerHeight, false);
    this.camera.aspect = innerWidth / innerHeight;
    this.camera.updateProjectionMatrix();
  }

  clear() {
    this.scene.traverse((object) => {
      object.geometry?.dispose();
      [object.material ?? []].flat().forEach((material) => material.dispose());
    });
    this.scene.clear();
  }

  onWall(x, y, forward = 0) {
    const angle = (x * this.width) / this.radius;
    const radius = this.radius - forward;
    return new THREE.Vector3(Math.sin(angle) * radius, y * HEIGHT, this.radius - Math.cos(angle) * radius);
  }

  addPlate({ x, y, branch }, size) {
    const [width, height] = [size.width * this.width, size.height * HEIGHT];
    const corner = parseFloat(getComputedStyle(this.slides[1]).borderRadius) * this.unit;
    const geometry = new THREE.ExtrudeGeometry(roundedRectangle(width, height, corner), {
      depth: THICKNESS,
      bevelEnabled: false,
      curveSegments: 6,
    });
    geometry.translate(0, 0, -THICKNESS);
    const side = branch === null ? new THREE.Color("white") : this.colors.branches[branch];
    const face = size === BRANCH_SIZE ? side : this.colors.ground;
    const plate = new THREE.Mesh(geometry, [
      new THREE.MeshBasicMaterial({ color: face }),
      new THREE.MeshBasicMaterial({ color: side.clone().multiplyScalar(0.72) }),
    ]);
    plate.position.copy(this.onWall(x, y));
    plate.rotation.y = (-x * this.width) / this.radius;
    plate.userData = { width, height, home: plate.position.clone() };
    plate.updateMatrixWorld();
    this.scene.add(plate);
    return plate;
  }

  addLine(connector) {
    const points = curve(connector).flatMap(([x, y]) => this.onWall(x, y, -THICKNESS / 2).toArray());
    const material = new LineMaterial({
      color: this.colors.branches[connector.branch],
      linewidth: connector.main ? 0.3 : 0.2,
      worldUnits: true,
    });
    const line = new Line2(new LineGeometry().setPositions(points), material);
    line.userData = connector;
    this.scene.add(line);
    return line;
  }

  /** Where the root and the branches are on the title slide, how large, and the space they take. */
  fold() {
    const upright = this.camera.aspect < 1;
    const { root, branch, places } = FOLDED_UPRIGHT;
    const scaleOf = (plate, { width, height }) =>
      new THREE.Vector3(width / plate.userData.width, height / plate.userData.height, 1);
    const none = new THREE.Vector3(1, 1, 1);
    const branches = this.branches.map(({ userData: { home } }, index) => {
      const { x, y } = places[index];
      return upright ? new THREE.Vector3(x, y, 0) : new THREE.Vector3(home.x, home.y * FOLDED_HEIGHT, home.z);
    });
    const branchScale = upright ? scaleOf(this.branches[0], branch) : none;
    const { width, height } = this.branches[0].userData;
    const edge = (branchScale.y * height) / 2;
    return {
      upright,
      branches,
      branchScale,
      rootScale: upright ? scaleOf(this.plates[0], root) : none,
      right: Math.max(...branches.map(({ x }) => x)) + (branchScale.x * width) / 2,
      top: Math.max(...branches.map(({ y }) => y)) + edge,
      bottom: Math.min(...branches.map(({ y }) => y)) - edge,
    };
  }

  /**
   * On the title slide the map is folded: only the root and the branches show. `open` goes from 0 to 1 while the
   * branches move to their places and the slides grow out of them.
   */
  unfold(open) {
    if (open === this.opened) return;
    this.opened = open;
    const { branches, branchScale, rootScale } = this.folded;
    const whole = new THREE.Vector3(1, 1, 1);
    this.plates[0].scale.lerpVectors(rootScale, whole, open);
    this.branches.forEach((plate, index) => {
      plate.position.lerpVectors(branches[index], plate.userData.home, open);
      plate.scale.lerpVectors(branchScale, whole, open);
    });
    this.plates.slice(1).forEach((plate, index) => {
      const branch = this.branches[PLACES[index + 1].branch];
      plate.position.lerpVectors(branch.position, plate.userData.home, open);
      plate.visible = open > 0.05;
      plate.scale.setScalar(Math.max(open, 0.01));
    });
    for (const plate of [...this.plates, ...this.branches]) plate.updateMatrixWorld();
    for (const line of this.lines) this.reshape(line, open);
    this.sizeLabels();
  }

  reshape(line, open) {
    const { main, branch } = line.userData;
    line.visible = main || open === 1;
    if (!main) return;
    const [root, plate] = [this.plates[0], this.branches[branch]];
    const side = Math.sign(plate.userData.home.x);
    const half = ({ scale, userData }) => (side * scale.x * userData.width) / 2;
    // Upright, the branches stand above and below the root, so their connectors start behind its middle.
    const start = half(root) * (this.folded.upright ? open : 1);
    const points = curve({ start: [start, 0], end: [plate.position.x - half(plate), plate.position.y] });
    const depth = (index) => (plate.position.z * index) / (points.length - 1) - THICKNESS / 2;
    line.geometry.setPositions(points.flatMap(([x, y], index) => [x, y, depth(index)]));
  }

  /** How far the map is open at a slide. */
  openAt(index, overview) {
    return index === 0 && !overview ? 0 : 1;
  }

  /** On small screens the cards are a list instead, and only the plates stay on the map. */
  setList(asList) {
    this.asList = asList;
    if (asList) this.cards.forEach((card) => card.removeAttribute("style"));
    this.rebuild();
  }

  sizeCards() {
    const ratio = this.panel.height / this.panel.width;
    const corner = (parseFloat(getComputedStyle(this.slides[1]).borderRadius) * CARD_WIDTH) / this.panel.width;
    const size = (element, width, height) => Object.assign(element.style, { width: `${width}px`, height: `${height}px` });
    for (const card of this.asList ? [] : this.cards) {
      size(card, CARD_WIDTH, CARD_WIDTH * ratio);
      card.style.borderRadius = `${corner}px`;
    }
    this.rootLabel.hidden = !this.asList;
  }

  /** Labels have the proportions that their plates have at the moment, so their texts are not stretched. */
  sizeLabels() {
    const fit = (element, width, { scale, userData }) => {
      const ratio = (scale.y * userData.height) / (scale.x * userData.width);
      Object.assign(element.style, { width: `${width}px`, height: `${width * ratio}px` });
    };
    this.labels.forEach((label, index) => fit(label, LABEL_WIDTH, this.branches[index]));
    fit(this.rootLabel, CARD_WIDTH, this.plates[0]);
  }

  // Places for the camera

  /** A point given from the middle of a plate, where the plate is in the open map. */
  pointAt(plate, vector) {
    return vector.applyQuaternion(plate.quaternion).add(plate.userData.home);
  }

  poseOfSlide(index) {
    if (index === 0) return this.poseOfTitle();
    const plate = this.plates[index];
    const { panel, unit, window } = this;
    const right = (window.width / 2 - panel.x - panel.width / 2) * unit;
    const up = (panel.y + panel.height / 2 - window.height / 2) * unit;
    const position = this.pointAt(plate, new THREE.Vector3(right, up, this.restDistance()));
    return { position, quaternion: plate.quaternion.clone() };
  }

  restDistance() {
    return (this.window.height * this.unit) / 2 / tangent;
  }

  /** The folded map stands beside the title, or below it on an upright window, and fills that part. */
  poseOfTitle() {
    const { aspect } = this.camera;
    const { upright, right, top, bottom } = this.folded;
    // The middle of that part and half its size, as shares of half the window. The controls are below it.
    const part = upright ? { x: 0, y: -0.36, width: 0.92, height: 0.46 } : { x: 0.47, y: 0.05, width: 0.46, height: 0.8 };
    const distance = Math.max((top - bottom) / 2 / part.height, right / aspect / part.width) / tangent;
    const middle = (top + bottom) / 2;
    const target = new THREE.Vector3(-part.x * tangent * aspect * distance, middle - part.y * tangent * distance, 0);
    const turn = upright ? 0 : 0.3;
    const position = new THREE.Vector3(-Math.sin(turn), 0, Math.cos(turn)).multiplyScalar(distance).add(target);
    return this.lookingAt(position, target);
  }

  poseOfOverview() {
    const far = this.plates.map((plate) => {
      const { width, height } = plate.userData;
      const outside = Math.sign(plate.userData.home.x) * (width / 2);
      const { x, z } = this.pointAt(plate, new THREE.Vector3(outside, 0, 0));
      const y = Math.abs(plate.userData.home.y) + height / 2;
      return z + Math.max((Math.abs(x) * 1.03) / this.camera.aspect, y * 1.12) / tangent;
    });
    const distance = Math.max(...far);
    const down = -distance * tangent * 0.05;
    return this.lookingAt(new THREE.Vector3(0, down, distance), new THREE.Vector3(0, down, 0));
  }

  lookingAt(position, target) {
    const matrix = new THREE.Matrix4().lookAt(position, target, this.camera.up);
    return { position, quaternion: new THREE.Quaternion().setFromRotationMatrix(matrix) };
  }

  pose() {
    return this.overview ? this.poseOfOverview() : this.poseOfSlide(this.index);
  }

  // Moving

  show(index, overview) {
    if (index === this.index && overview === this.overview) return;
    if (index !== this.index) this.previous = this.index;
    this.index = index;
    this.overview = overview;
    this.slides.forEach((slide, i) => i !== index && i !== this.previous && slide.classList.remove("shown"));
    if (this.reduced.matches) this.jump();
    else this.fly();
  }

  jump() {
    cancelAnimationFrame(this.frame);
    const { position, quaternion } = this.pose();
    this.camera.position.copy(position);
    this.camera.quaternion.copy(quaternion);
    this.unfold(this.openAt(this.index, this.overview));
    this.rest();
  }

  /** From wherever the camera is now, back a little to see the way, and on to the next place. */
  fly() {
    cancelAnimationFrame(this.frame);
    const from = { position: this.camera.position.clone(), quaternion: this.camera.quaternion.clone() };
    const to = this.pose();
    const distance = from.position.distanceTo(to.position);
    const duration = THREE.MathUtils.clamp(700 + distance * 12, 900, 1700);
    const back = new THREE.Vector3(0, 0, this.overview ? 0 : distance * 0.35);
    const [opened, open] = [this.opened, this.openAt(this.index, this.overview)];
    const start = performance.now();
    const step = (now) => {
      const t = Math.min(1, Math.max(0, now - start) / duration);
      const moved = ease(t);
      this.camera.position.lerpVectors(from.position, to.position, moved);
      this.camera.position.addScaledVector(back, Math.sin(Math.PI * moved));
      this.camera.quaternion.slerpQuaternions(from.quaternion, to.quaternion, moved);
      this.unfold(t === 1 ? open : opened + (open - opened) * ease(Math.min(1, t * 1.4)));
      if (t === 1) return this.rest();
      this.draw(moved);
      this.frame = requestAnimationFrame(step);
    };
    this.frame = requestAnimationFrame(step);
  }

  rest() {
    this.previous = null;
    for (const card of this.cards) card.style.opacity = "";
    this.draw(1);
    this.settle();
  }

  /** At rest a slide has no transform at all, so its text is as sharp as on any page. */
  settle() {
    this.slides.forEach((slide, index) => {
      const here = index === this.index && !this.overview;
      slide.classList.toggle("shown", here);
      slide.style.transform = "";
      slide.style.opacity = "";
      slide.style.display = "";
    });
  }

  // Drawing

  draw(moved) {
    this.camera.updateMatrixWorld();
    this.renderer.render(this.scene, this.camera);
    this.view = this.viewMatrix();
    if (!this.asList) this.cards.forEach((card, index) => this.place(card, this.plates[index]));
    else this.place(this.rootLabel, this.plates[0]);
    this.labels.forEach((label, index) => this.place(label, this.branches[index]));
    for (const index of [this.previous, this.index]) {
      if (index !== null) this.drawSlide(index, moved);
    }
  }

  drawSlide(index, moved) {
    const slide = this.slides[index];
    const coming = index === this.index && !this.overview;
    if (index === 0) {
      const opacity = coming ? moved * 2 - 1 : 1 - moved * 3;
      this.fade(slide, this.reduced.matches && coming ? 1 : opacity);
      return;
    }
    const plate = this.plates[index];
    const near = this.restDistance() / this.camera.position.distanceTo(plate.position);
    this.fade(slide, THREE.MathUtils.smoothstep(near, 0.35, 0.7));
    if (!this.asList) this.cards[index].style.opacity = 1 - THREE.MathUtils.smoothstep(near, 0.2, 0.35);
    this.place(slide, plate, this.panel);
  }

  fade(slide, opacity) {
    slide.style.opacity = opacity;
    slide.classList.toggle("shown", opacity > 0);
  }

  /** From the scene to pixels of the window. */
  viewMatrix() {
    const { width, height } = this.window;
    const pixels = new THREE.Matrix4().set(width / 2, 0, 0, width / 2, 0, -height / 2, 0, height / 2, 0, 0, 1, 0, 0, 0, 0, 1);
    return pixels.multiply(this.camera.projectionMatrix).multiply(this.camera.matrixWorldInverse);
  }

  /** Puts an element on the face of a plate. `offset` is where the element is without a transform. */
  place(element, plate, offset = { x: 0, y: 0 }) {
    const { width, height } = plate.userData;
    const inFront = plate.position.clone().applyMatrix4(this.camera.matrixWorldInverse).z < -1;
    const shown = inFront && plate.visible;
    element.style.display = shown ? "" : "none";
    if (!shown) return;
    const [w, h] = [element.offsetWidth, element.offsetHeight];
    const local = new THREE.Matrix4().set(
      width / w, 0, 0, -width / 2,
      0, -height / h, 0, height / 2,
      0, 0, 1, 0,
      0, 0, 0, 1,
    );
    const matrix = new THREE.Matrix4().makeTranslation(-offset.x, -offset.y, 0);
    matrix.multiply(this.view).multiply(plate.matrixWorld).multiply(local);
    const m = matrix.elements;
    // Everything on the plate has z = 0, and a flat result needs no depth either.
    const flat = [m[0], m[1], 0, m[3], m[4], m[5], 0, m[7], 0, 0, m[15], 0, m[12], m[13], 0, m[15]];
    element.style.transform = `matrix3d(${flat.map((value) => value / m[15]).join(",")})`;
  }
}
