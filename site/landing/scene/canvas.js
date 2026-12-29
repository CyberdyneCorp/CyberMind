// The canvas behind the map: a fine grid in a pool of light, and the beam of the lighthouse, which turns from the root
// to the branch that the reader has reached. Far from the middle everything fades into the colour of the page.

import { Mesh, PlaneGeometry, ShaderMaterial, Vector2, Vector3 } from "three";
import { CANVAS } from "./space.js";

const SIZE = 9000;
const TURN_SPEED = 3.2;

const VERTEX = /* glsl */ `
  varying vec2 vAt;
  void main() {
    vec4 at = modelMatrix * vec4(position, 1.0);
    vAt = at.xy;
    gl_Position = projectionMatrix * viewMatrix * at;
  }
`;

const FRAGMENT = /* glsl */ `
  uniform vec3 ground;
  uniform vec3 light;
  uniform vec2 middle;
  uniform float reach;
  uniform vec2 lamp;
  uniform vec2 beam;
  varying vec2 vAt;
  float grid() {
    vec2 away = abs(fract(vAt / 64.0 - 0.5) - 0.5) * 64.0;
    vec2 width = fwidth(vAt);
    vec2 line = 1.0 - smoothstep(width * 0.5, width * 1.5, away);
    return max(line.x, line.y);
  }
  float noise() {
    return fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453) - 0.5;
  }
  void main() {
    float pool = 1.0 - smoothstep(0.0, 1.0, distance(vAt, middle) / reach);
    vec2 ray = vAt - lamp;
    float far = length(ray);
    float inside = smoothstep(0.955, 0.998, dot(ray / max(far, 1.0), beam));
    float shine = inside * smoothstep(20.0, 160.0, far) * (1.0 - smoothstep(0.15, 0.75, far / reach));
    float amount = pool * 0.11 + shine * 0.26 + grid() * pool * (0.09 + shine * 0.15);
    gl_FragColor = vec4(mix(ground, light, amount) + noise() / 255.0, 1.0);
  }
`;

export class Canvas extends Mesh {
  #angle = 0.5;

  constructor({ stage, glow }) {
    const uniforms = {
      ground: { value: new Vector3(...stage) },
      light: { value: new Vector3(...glow) },
      middle: { value: new Vector2() },
      reach: { value: 1 },
      lamp: { value: new Vector2() },
      beam: { value: new Vector2(1, 0) },
    };
    super(new PlaneGeometry(SIZE, SIZE), new ShaderMaterial({ vertexShader: VERTEX, fragmentShader: FRAGMENT, uniforms, depthWrite: false }));
    this.position.z = CANVAS;
    this.renderOrder = -1;
  }

  /** The light lies where the camera looks and reaches as far as it sees. */
  follow({ x, y, reach }) {
    this.position.x = x;
    this.position.y = y;
    this.material.uniforms.middle.value.set(x, y);
    this.material.uniforms.reach.value = reach;
  }

  /** Turns the beam from the lamp towards a card, the short way round. Returns whether it is still turning. */
  shine(lamp, target, time) {
    const goal = Math.atan2(target.y - lamp.y, target.x - lamp.x);
    const rest = Math.atan2(Math.sin(goal - this.#angle), Math.cos(goal - this.#angle));
    this.#angle += rest * (1 - Math.exp(-time * TURN_SPEED));
    const { uniforms } = this.material;
    uniforms.lamp.value.set(lamp.x, lamp.y);
    uniforms.beam.value.set(Math.cos(this.#angle), Math.sin(this.#angle));
    return Math.abs(rest) > 0.003;
  }

  dispose() {
    this.geometry.dispose();
    this.material.dispose();
  }
}
