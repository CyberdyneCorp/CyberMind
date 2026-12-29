// The cards: slabs with round corners and text, and their shadows. All are drawn with two calls. The corners stay
// round while a card changes its size, because the vertex shader builds the outline from the size and the radius.

import {
  DynamicDrawUsage,
  Float32BufferAttribute,
  Group,
  InstancedBufferAttribute,
  InstancedBufferGeometry,
  Mesh,
  ShaderMaterial,
  Vector3,
} from "three";
import { CANVAS, THICKNESS } from "./space.js";

const CORNER_STEPS = 6;

const PLACE = /* glsl */ `
  attribute vec3 rim;        // direction from the middle of the corner, and 1 on the edge of the slab
  attribute vec3 place;
  attribute vec4 shape;      // width, height, radius, scale
`;

/** Distance to the edge of a rectangle with round corners, negative inside. */
const ROUND_BOX = /* glsl */ `
  float roundBox(vec2 at, vec2 halfSize, float radius) {
    vec2 q = abs(at) - halfSize + radius;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radius;
  }
`;

/** The light comes from above on the left. A lit card belongs to the branch in the beam. */
const CARD_VERTEX = /* glsl */ `
  ${PLACE}
  attribute vec2 lean;
  attribute vec3 fill;
  attribute vec3 edge;
  attribute vec3 text;
  attribute vec4 cells;
  attribute float swap;
  attribute float lit;
  varying vec2 vLocal;
  varying vec3 vShape;
  varying vec3 vColor;
  varying vec3 vText;
  varying vec4 vCells;
  varying float vSwap;
  varying float vLit;
  varying float vFront;
  void main() {
    vLocal = position.xy * (shape.xy * 0.5 - shape.z) + rim.xy * shape.z;
    vShape = vec3(shape.xy * 0.5, shape.z);
    float light = 0.8 + 0.3 * dot(rim.xy, vec2(-0.45, 0.89));
    vColor = mix(fill, edge * light, rim.z);
    vText = text;
    vCells = cells;
    vSwap = swap;
    vLit = lit;
    vFront = 1.0 - rim.z;
    vec3 at = place + vec3(vLocal * shape.w, position.z * ${THICKNESS.toFixed(1)} * shape.w + dot(vLocal, lean));
    gl_Position = projectionMatrix * modelViewMatrix * vec4(at, 1.0);
  }
`;

const CARD_FRAGMENT = /* glsl */ `
  uniform sampler2D labels;
  uniform vec3 grid;
  varying vec2 vLocal;
  varying vec3 vShape;
  varying vec3 vColor;
  varying vec3 vText;
  varying vec4 vCells;
  varying float vSwap;
  varying float vLit;
  varying float vFront;
  ${ROUND_BOX}
  float ink(vec2 cell) {
    vec2 offset = vec2(vLocal.x, -vLocal.y) * grid.x;
    vec2 inside = step(abs(offset), grid.yz);
    return texture2D(labels, cell + offset).r * inside.x * inside.y;
  }
  void main() {
    float height = vLocal.y / vShape.y;
    float brim = smoothstep(-2.4, -1.0, roundBox(vLocal, vShape.xy, vShape.z)) * smoothstep(-0.2, 1.0, height);
    float bright = vFront * (brim * 0.55 + vLit * 0.1);
    vec3 face = mix(vColor * (1.0 + 0.04 * height * vFront), vec3(1.0), bright);
    float title = ink(vCells.xy) * clamp(1.0 - vSwap * 2.0, 0.0, 1.0);
    float member = ink(vCells.zw) * clamp(vSwap * 2.0 - 1.0, 0.0, 1.0);
    gl_FragColor = vec4(mix(face, vText, (title + member) * vFront), 1.0);
  }
`;

/** Shadows lie on the canvas at the back. The higher the card, the further away, softer and paler they are. */
const SHADOW_VERTEX = /* glsl */ `
  ${PLACE}
  varying vec2 vLocal;
  varying vec3 vShape;
  varying float vBlur;
  varying float vStrength;
  void main() {
    float height = place.z - (${CANVAS.toFixed(1)});
    vBlur = 8.0 + height * 0.13;
    vStrength = 0.75 / (1.0 + height * 0.004) * min(shape.w, 1.0);
    vShape = vec3(shape.xy * 0.5, shape.z + vBlur * 0.5) * vec3(vec2(shape.w), 1.0);
    vLocal = position.xy * (vShape.xy + vBlur);
    vec2 at = place.xy + vLocal + vec2(0.12, -0.24) * height;
    gl_Position = projectionMatrix * modelViewMatrix * vec4(at, ${(CANVAS + 1).toFixed(1)}, 1.0);
  }
`;

const SHADOW_FRAGMENT = /* glsl */ `
  uniform vec3 color;
  varying vec2 vLocal;
  varying vec3 vShape;
  varying float vBlur;
  varying float vStrength;
  ${ROUND_BOX}
  void main() {
    float radius = min(vShape.z, min(vShape.x, vShape.y));
    float away = roundBox(vLocal, vShape.xy, radius);
    gl_FragColor = vec4(color, vStrength * (1.0 - smoothstep(-vBlur, vBlur, away)));
  }
`;

/** The points around a card: the corner they belong to and their direction from its middle. */
function rimPoints() {
  const points = [];
  const corners = [[1, 1], [-1, 1], [-1, -1], [1, -1]];
  corners.forEach((corner, index) => {
    for (let step = 0; step <= CORNER_STEPS; step += 1) {
      const angle = ((index + step / CORNER_STEPS) * Math.PI) / 2;
      points.push({ corner, rim: [Math.cos(angle), Math.sin(angle)] });
    }
  });
  return points;
}

function slabGeometry() {
  const points = rimPoints();
  const count = points.length;
  const position = [0, 0, 1];
  const rim = [0, 0, 0];
  const add = (z, side) =>
    points.forEach((point) => {
      position.push(...point.corner, z);
      rim.push(...point.rim, side);
    });
  add(1, 0);
  add(1, 1);
  add(0, 1);
  const index = [];
  for (let from = 0; from < count; from += 1) {
    const to = (from + 1) % count;
    const front = 1 + count;
    const back = front + count;
    index.push(0, 1 + from, 1 + to);
    index.push(front + from, back + from, back + to, front + from, back + to, front + to);
  }
  const geometry = new InstancedBufferGeometry();
  geometry.setAttribute("position", new Float32BufferAttribute(position, 3));
  geometry.setAttribute("rim", new Float32BufferAttribute(rim, 3));
  geometry.setIndex(index);
  return geometry;
}

const PER_CARD = { place: 3, shape: 4, lean: 2, fill: 3, edge: 3, text: 3, cells: 4, swap: 1, lit: 1 };

export class Cards extends Group {
  constructor(capacity, labels, shadow) {
    super();
    this.geometry = slabGeometry();
    for (const [name, size] of Object.entries(PER_CARD)) {
      const attribute = new InstancedBufferAttribute(new Float32Array(capacity * size), size);
      this.geometry.setAttribute(name, attribute.setUsage(DynamicDrawUsage));
    }
    this.materials = [
      new ShaderMaterial({
        vertexShader: SHADOW_VERTEX,
        fragmentShader: SHADOW_FRAGMENT,
        uniforms: { color: { value: new Vector3(...shadow) } },
        transparent: true,
        depthWrite: false,
      }),
      new ShaderMaterial({
        vertexShader: CARD_VERTEX,
        fragmentShader: CARD_FRAGMENT,
        uniforms: { labels: { value: labels.texture }, grid: { value: new Vector3(...labels.grid) } },
      }),
    ];
    this.materials.forEach((material, order) => {
      const mesh = new Mesh(this.geometry, material);
      mesh.frustumCulled = false;
      mesh.renderOrder = order * 2;
      this.add(mesh);
    });
  }

  /** `values` has one entry for each name in PER_CARD. */
  set(index, values) {
    for (const [name, size] of Object.entries(PER_CARD)) {
      const value = values[name];
      const { array } = this.geometry.attributes[name];
      if (size === 1) array[index] = value;
      else array.set(value, index * size);
    }
  }

  flush(count) {
    this.geometry.instanceCount = count;
    for (const name of Object.keys(PER_CARD)) this.geometry.attributes[name].needsUpdate = true;
  }

  dispose() {
    this.geometry.dispose();
    this.materials.forEach((material) => material.dispose());
  }
}
