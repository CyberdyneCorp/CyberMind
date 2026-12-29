// The connectors: round tubes along cubic curves, bent by the graphics card from four points, with
// the marks at their ends (arrows and diamonds). A pulse of light can run along them.

import {
  Color,
  ConeGeometry,
  DynamicDrawUsage,
  Float32BufferAttribute,
  Group,
  InstancedBufferAttribute,
  InstancedBufferGeometry,
  InstancedMesh,
  Matrix4,
  Mesh,
  MeshBasicMaterial,
  OctahedronGeometry,
  Quaternion,
  SRGBColorSpace,
  ShaderMaterial,
  Vector3,
} from "three";

const ALONG = 28;
const AROUND = 6;

const BEND = /* glsl */ `
  attribute vec3 p0;
  attribute vec3 p1;
  attribute vec3 p2;
  attribute vec3 p3;
  attribute vec4 paint;      // colour and radius
  attribute float pulse;     // where the light is, 0 at the start and 1 at the end
  vec3 curve(float t) {
    float s = 1.0 - t;
    return s * s * s * p0 + 3.0 * s * s * t * p1 + 3.0 * s * t * t * p2 + t * t * t * p3;
  }
  vec3 normalAt(float t, vec2 around) {
    vec3 forward = curve(min(t + 0.01, 1.0)) - curve(max(t - 0.01, 0.0)) + vec3(1e-5, 0.0, 0.0);
    vec3 across = normalize(cross(normalize(forward), vec3(0.0, 0.0, 1.0)));
    return across * around.x + normalize(cross(across, forward)) * around.y;
  }
`;

const TUBE_VERTEX = /* glsl */ `
  ${BEND}
  varying vec3 vColor;
  varying float vPulse;
  void main() {
    vec3 normal = normalAt(position.x, position.yz);
    vColor = paint.rgb * (0.88 + 0.12 * smoothstep(-0.4, 0.6, normal.z));
    vPulse = 1.0 - smoothstep(0.0, 0.22, abs(position.x - pulse));
    vec3 at = curve(position.x) + normal * paint.w * (1.0 + vPulse * 0.9);
    gl_Position = projectionMatrix * modelViewMatrix * vec4(at, 1.0);
  }
`;

const FRAGMENT = /* glsl */ `
  varying vec3 vColor;
  varying float vPulse;
  void main() {
    gl_FragColor = vec4(mix(vColor, vec3(1.0), vPulse), 1.0);
  }
`;

function tubeGeometry() {
  const position = [];
  const index = [];
  for (let step = 0; step <= ALONG; step += 1) {
    for (let turn = 0; turn < AROUND; turn += 1) {
      const angle = (turn / AROUND) * Math.PI * 2;
      position.push(step / ALONG, Math.cos(angle), Math.sin(angle));
    }
  }
  for (let step = 0; step < ALONG; step += 1) {
    for (let turn = 0; turn < AROUND; turn += 1) {
      const a = step * AROUND + turn;
      const b = step * AROUND + ((turn + 1) % AROUND);
      index.push(a, b, a + AROUND, b, b + AROUND, a + AROUND);
    }
  }
  const geometry = new InstancedBufferGeometry();
  geometry.setAttribute("position", new Float32BufferAttribute(position, 3));
  geometry.setIndex(index);
  return geometry;
}

const POINTS = ["p0", "p1", "p2", "p3"];
const MARK_ENDS = { arrow: [3, 2], diamond: [0, 1] };
const UP = new Vector3(0, 1, 0);

/** Points the marks along the last part of a curve. */
class Marks extends InstancedMesh {
  #direction = new Vector3();
  #turn = new Quaternion();
  #at = new Vector3();
  #matrix = new Matrix4();
  #size = new Vector3();
  #color = new Color();

  constructor(geometry, capacity) {
    super(geometry, new MeshBasicMaterial(), capacity);
    this.frustumCulled = false;
    this.renderOrder = 2;
    for (let index = 0; index < capacity; index += 1) this.setColorAt(index, this.#color);
  }

  /** Puts a mark with its tip at one point of the curve, away from another. Both are numbers from 0 to 3. */
  point(index, curve, [tip, back], color, size) {
    const [x, y, z] = curve.slice(tip * 3, tip * 3 + 3);
    this.#direction.set(x - curve[back * 3], y - curve[back * 3 + 1], z - curve[back * 3 + 2]);
    if (this.#direction.lengthSq() < 1e-6) this.#direction.copy(UP);
    this.#direction.normalize();
    this.#turn.setFromUnitVectors(UP, this.#direction);
    this.#at.set(x, y, z);
    this.#matrix.compose(this.#at, this.#turn, this.#size.setScalar(Math.max(size, 1e-4)));
    this.setMatrixAt(index, this.#matrix);
    this.setColorAt(index, this.#color.setRGB(...color, SRGBColorSpace));
  }

  flush(count) {
    this.count = count;
    this.instanceMatrix.needsUpdate = true;
    this.instanceColor.needsUpdate = true;
  }
}

export class Connectors extends Group {
  constructor(capacity) {
    super();
    this.geometry = tubeGeometry();
    for (const name of POINTS) this.#attribute(name, capacity, 3);
    this.#attribute("paint", capacity, 4);
    this.#attribute("pulse", capacity, 1);
    this.material = new ShaderMaterial({ vertexShader: TUBE_VERTEX, fragmentShader: FRAGMENT });
    const tubes = new Mesh(this.geometry, this.material);
    tubes.frustumCulled = false;
    tubes.renderOrder = 2;
    this.add(tubes);
    // Both marks have their tip at the origin and point upwards.
    this.marks = {
      arrow: new Marks(new ConeGeometry(4.5, 11, 12).translate(0, -5.5, 0), capacity),
      diamond: new Marks(new OctahedronGeometry(1).scale(5, 9, 5).translate(0, -9, 0), capacity),
    };
    this.add(...Object.values(this.marks));
  }

  #attribute(name, capacity, size) {
    const attribute = new InstancedBufferAttribute(new Float32Array(capacity * size), size);
    this.geometry.setAttribute(name, attribute.setUsage(DynamicDrawUsage));
  }

  /** `marks` gives the size of each mark from 0 to 1, as { arrow, diamond }. The diamond is at the start. */
  set(index, curve, { color, radius, marks, pulse }) {
    const { attributes } = this.geometry;
    POINTS.forEach((name, point) => {
      for (let axis = 0; axis < 3; axis += 1) attributes[name].array[index * 3 + axis] = curve[point * 3 + axis];
    });
    attributes.paint.array.set(color, index * 4);
    attributes.paint.array[index * 4 + 3] = radius;
    attributes.pulse.array[index] = pulse;
    for (const [name, mesh] of Object.entries(this.marks)) mesh.point(index, curve, MARK_ENDS[name], color, marks[name]);
  }

  flush(count) {
    this.geometry.instanceCount = count;
    for (const name of [...POINTS, "paint", "pulse"]) this.geometry.attributes[name].needsUpdate = true;
    for (const mesh of Object.values(this.marks)) mesh.flush(count);
  }

  dispose() {
    this.geometry.dispose();
    this.material.dispose();
    for (const mesh of Object.values(this.marks)) {
      mesh.geometry.dispose();
      mesh.material.dispose();
      mesh.dispose();
    }
  }
}
