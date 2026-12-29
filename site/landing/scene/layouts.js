// Where the topics go in each form. Units are the pixels of the app at 100 %, y points up and z towards the reader.
// A layout is { places, spine }: places maps a topic id to { x, y, z, w, h, r, route, end }, where x and y are the
// middle of the card, `route` names the connector to it (see routes.js) and `end` the mark on that connector.
// `spine` is how far the backbone of a fishbone reaches, or null.

import { ROOT, childrenOf, isLeaf, mainsOf } from "./outline.js";
import { BACKBONE, DEPTH } from "./space.js";

const CORNER = [12, 8, 7];
const sum = (values) => values.reduce((total, value) => total + value, 0);
const largest = (values) => Math.max(0, ...values);

/** What every layout starts from: the branches with their leaves, and a way to put a topic somewhere. */
function begin(topics, sizes) {
  const places = new Map();
  const size = (topic) => sizes.get(topic.id).title;
  const put = (topic, x, y, more) => {
    const level = topic.id === ROOT ? 0 : isLeaf(topic) ? 2 : 1;
    const [w, h] = size(topic);
    places.set(topic.id, { x, y, z: DEPTH[level], w, h, r: CORNER[level], route: "side", end: null, ...more });
  };
  const branches = mainsOf(topics).map((main) => ({ main, leaves: childrenOf(topics, main.id) }));
  const root = topics.find((topic) => topic.id === ROOT);
  put(root, 0, 0);
  return { places, size, put, branches, root };
}

/** Topics that hang on their main topic are almost as far in front, or their connectors would look bent. */
const BESIDE = 45;
const LEAF_GAP = 12;
const BRANCH_GAP = 24;
const total = (lengths, gap) => sum(lengths) + gap * Math.max(0, lengths.length - 1);
const stackOf = (size, leaves) => total(leaves.map((leaf) => size(leaf)[1]), LEAF_GAP);
const heightsOf = (size, branches) =>
  branches.map(({ main, leaves }) => Math.max(size(main)[1], stackOf(size, leaves)));

/**
 * Stacks branches to one side of the root, centred on it. `start` and `top` put them somewhere
 * else, and `route` leads to them.
 */
function sideColumn({ size, put, root }, branches, direction, { start, top, route, ...more } = {}) {
  const heights = heightsOf(size, branches);
  const mainX = start ?? size(root)[0] / 2 + 72;
  top ??= total(heights, BRANCH_GAP) / 2;
  branches.forEach(({ main, leaves }, index) => {
    const middle = top - heights[index] / 2;
    const [width] = size(main);
    put(main, direction * (mainX + width / 2), middle, { ...more, route: route ?? "side" });
    let y = middle + stackOf(size, leaves) / 2;
    for (const leaf of leaves) {
      const [w, h] = size(leaf);
      put(leaf, direction * (mainX + width + 46 + w / 2), y - h / 2, more);
      y -= h + LEAF_GAP;
    }
    top -= heights[index] + BRANCH_GAP;
  });
}

/** On upright screens the branches stand above and below the root instead of beside it. */
function uprightColumns(start, branches, direction) {
  const { size, root } = start;
  const away = size(root)[1] / 2 + 34;
  const half = Math.ceil(branches.length / 2);
  const upper = branches.slice(0, half);
  const more = { start: 44, route: "trunk" };
  sideColumn(start, upper, direction, { ...more, top: away + total(heightsOf(size, upper), BRANCH_GAP) });
  sideColumn(start, branches.slice(half), direction, { ...more, top: -away });
}

function mindMap(topics, sizes, upright) {
  const start = begin(topics, sizes);
  const half = Math.ceil(start.branches.length / 2);
  if (upright) {
    uprightColumns(start, start.branches.slice(0, half), 1);
    uprightColumns(start, start.branches.slice(half), -1);
    return { places: start.places, spine: null };
  }
  sideColumn(start, start.branches.slice(0, half), 1);
  sideColumn(start, start.branches.slice(half), -1);
  return { places: start.places, spine: null };
}

/** An org chart whose branches are lists, as in the app when branches get the structure "Tree Chart". */
function orgLists(topics, sizes) {
  const { places, size, put, branches } = begin(topics, sizes);
  const indent = 30;
  const widths = branches.map(({ main, leaves }) =>
    largest([size(main)[0], ...leaves.map((leaf) => indent + size(leaf)[0])]),
  );
  let left = -total(widths, BRANCH_GAP) / 2;
  branches.forEach(({ main, leaves }, index) => {
    put(main, left + size(main)[0] / 2, -124, { route: "down" });
    leaves.forEach((leaf, row) => {
      const [w, h] = size(leaf);
      put(leaf, left + indent + w / 2, -178 - row * (h + LEAF_GAP), { route: "elbow", z: BESIDE });
    });
    left += widths[index] + BRANCH_GAP;
  });
  return { places, spine: null };
}

function orgChart(topics, sizes, upright) {
  if (upright) return orgLists(topics, sizes);
  const { places, size, put, branches } = begin(topics, sizes);
  const gap = 14;
  const between = 34;
  const row = (leaves) => sum(leaves.map((leaf) => size(leaf)[0])) + gap * Math.max(0, leaves.length - 1);
  const widths = branches.map(({ main, leaves }) => Math.max(size(main)[0], row(leaves)));
  let left = -(sum(widths) + between * (branches.length - 1)) / 2;
  branches.forEach(({ main, leaves }, index) => {
    const middle = left + widths[index] / 2;
    put(main, middle, -124, { route: "down" });
    let x = middle - row(leaves) / 2;
    for (const leaf of leaves) {
      const [w] = size(leaf);
      put(leaf, x + w / 2, -240, { route: "down" });
      x += w + gap;
    }
    left += widths[index] + between;
  });
  return { places, spine: null };
}

/** Leaves are read from top to bottom, so above the line the first one is the furthest. */
const outward = (leaves, row, up) => (up > 0 ? leaves.length - 1 - row : row);

function timeline(topics, sizes) {
  const { places, size, put, branches, root } = begin(topics, sizes);
  let x = size(root)[0] / 2 + 56;
  branches.forEach(({ main, leaves }, index) => {
    const [width] = size(main);
    const up = index % 2 ? -1 : 1;
    put(main, x + width / 2, 0, { route: "chain" });
    leaves.forEach((leaf, row) => {
      const [w, h] = size(leaf);
      put(leaf, x + 30 + w / 2, up * (52 + outward(leaves, row, up) * (h + 12)), { route: "elbow", z: BESIDE });
    });
    x += Math.max(width, 30 + largest(leaves.map((leaf) => size(leaf)[0]))) + 44;
  });
  return { places, spine: null };
}

/** How far a rib of the fishbone leans to the right for every unit it goes away from the backbone. */
export const LEAN = 0.45;

function fishbone(topics, sizes) {
  const { places, size, put, branches, root } = begin(topics, sizes);
  let x = size(root)[0] / 2 + 26;
  let spine = x;
  branches.forEach(({ main, leaves }, index) => {
    const up = index % 2 ? -1 : 1;
    const step = 41;
    const away = Math.max(2, leaves.length) * step + 48;
    // Ribs come towards the reader above the backbone and go back below it.
    const z = (distance) => BACKBONE + up * distance * 0.35;
    leaves.forEach((leaf, row) => {
      const distance = 36 + outward(leaves, row, up) * step;
      const [w] = size(leaf);
      put(leaf, x + distance * LEAN + 44 + w / 2, up * distance, { route: "twig", z: z(distance) });
    });
    put(main, x + away * LEAN, up * away, { route: "rib", z: z(away) });
    spine = x;
    x += largest([size(main)[0], ...leaves.map((leaf) => size(leaf)[0] + 44)]) + 62;
  });
  return { places, spine };
}

function flowchart(topics, sizes) {
  const start = begin(topics, sizes);
  sideColumn(start, start.branches, 1, { end: "arrow", r: 4 });
  const first = start.places.get(ROOT);
  first.r = first.h / 2;
  return { places: start.places, spine: null };
}

const ROW = 27;

/** One class: the main topic is its name, the leaves are its rows. */
function putClass({ put }, sizes, { main, leaves }, x, top) {
  const width = classWidth(sizes, { main, leaves });
  put(main, x, top - 18, { w: width, h: 36, r: 3, route: "link", end: "diamond", z: 62 });
  leaves.forEach((leaf, row) => {
    const y = top - 36 - ROW * (row + 0.5);
    put(leaf, x, y, { w: width, h: ROW, r: 1, route: "none", z: 60 });
  });
}

function classWidth(sizes, { main, leaves }) {
  return Math.max(120, ...[main, ...leaves].map((topic) => sizes.get(topic.id).member[0]));
}

function classDiagram(topics, sizes) {
  const start = begin(topics, sizes);
  const { places, branches, root } = start;
  const gap = 48;
  const below = branches.slice(1, -1);
  const rowWidth = sum(below.map((branch) => classWidth(sizes, branch))) + gap * (below.length - 1);
  start.put(root, 0, 96, { w: sizes.get(ROOT).member[0], h: 54, r: 3, z: 100 });
  const sides = [branches[0], branches.at(-1)];
  sides.forEach((branch, index) => {
    const x = (index ? 1 : -1) * (rowWidth / 2 - classWidth(sizes, branch) / 2 + 24);
    putClass(start, sizes, branch, x, 150);
  });
  let left = -rowWidth / 2;
  for (const branch of below) {
    const width = classWidth(sizes, branch);
    putClass(start, sizes, branch, left + width / 2, -40);
    left += width + gap;
  }
  return { places, spine: null };
}

const LAYOUTS = {
  "mind-map": mindMap,
  "org-chart": orgChart,
  fishbone,
  timeline,
  flowchart,
  "class-diagram": classDiagram,
};

/**
 * All layouts of an outline by name, with the box around their cards: { left, right, bottom, top }. `upright` asks for
 * narrow forms, for screens that are higher than wide.
 */
export function layOut(topics, sizes, upright) {
  const entries = Object.entries(LAYOUTS).map(([name, make]) => {
    const layout = make(topics, sizes, upright);
    return [name, { ...layout, bounds: boundsOf(layout.places) }];
  });
  return Object.fromEntries(entries);
}

function boundsOf(places) {
  const all = [...places.values()];
  return {
    left: Math.min(...all.map((place) => place.x - place.w / 2)),
    right: Math.max(...all.map((place) => place.x + place.w / 2)),
    bottom: Math.min(...all.map((place) => place.y - place.h / 2)),
    top: Math.max(...all.map((place) => place.y + place.h / 2)),
  };
}
