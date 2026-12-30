// Where everything is in the map of the talk, in units of one slide: x to the right, y up.
// The root is in the middle, branches read clockwise from the top right, as in the app.

export const BRANCHES = [
  { title: "Why", x: 0.85, y: 2.25 },
  { title: "What it does", x: 0.85, y: -0.75 },
  { title: "How it is built", x: -0.85, y: 1.5 },
  { title: "Open", x: -0.85, y: -0.75 },
  { title: "Next", x: -0.85, y: -2.25 },
];

const NEAR = 1.85;
const FAR = 2.9;

// One entry for each slide, in order. `after` is the slide its line comes from; without it, the branch.
export const PLACES = [
  { x: 0, y: 0, branch: null },
  { x: NEAR, y: 2.25, branch: 0 },
  { x: FAR, y: 2.25, branch: 0, after: 1 },
  { x: NEAR, y: 0.75, branch: 1 },
  { x: FAR, y: 0.75, branch: 1, after: 3 },
  { x: NEAR, y: -0.75, branch: 1 },
  { x: FAR, y: -0.75, branch: 1, after: 5 },
  { x: NEAR, y: -2.25, branch: 1 },
  { x: FAR, y: -2.25, branch: 1, after: 7 },
  { x: -NEAR, y: 2.25, branch: 2 },
  { x: -FAR, y: 2.25, branch: 2, after: 9 },
  { x: -NEAR, y: 0.75, branch: 2 },
  { x: -NEAR, y: -0.75, branch: 3 },
  { x: -FAR, y: -0.75, branch: 3, after: 12 },
  { x: -NEAR, y: -2.25, branch: 4 },
  { x: -FAR, y: -2.25, branch: 4, after: 14 },
];

/**
 * On the title slide only the root and the branches show, closer together than in the open map. Upright windows get
 * other places and sizes, because plates have the shape of the window and would be too narrow for their names.
 * These are in units of the scene, where a slide is 10 high.
 */
export const FOLDED_HEIGHT = 0.6;
export const FOLDED_UPRIGHT = {
  root: { width: 9.5, height: 4.5 },
  branch: { width: 8, height: 3 },
  places: [
    { x: 4.8, y: 5.5 },
    { x: 4.8, y: -5.5 },
    { x: -4.8, y: 5.5 },
    { x: -4.8, y: -5.5 },
    { x: -4.8, y: -9.5 },
  ],
};

export const SLIDE_SIZE = { width: 1, height: 1 };
export const ROOT_SIZE = { width: 0.8, height: 0.8 };
export const BRANCH_SIZE = { width: 0.5, height: 0.3 };

const slideSize = (place) => (place.branch === null ? ROOT_SIZE : SLIDE_SIZE);

function joinSides(from, fromSize, to, toSize) {
  const side = Math.sign(to.x - from.x);
  return {
    start: [from.x + (side * fromSize.width) / 2, from.y],
    end: [to.x - (side * toSize.width) / 2, to.y],
  };
}

/** Start, end, branch and kind of every connector. */
export function connectors() {
  const root = PLACES[0];
  const main = BRANCHES.map((branch, index) => ({
    ...joinSides(root, ROOT_SIZE, branch, BRANCH_SIZE),
    branch: index,
    main: true,
  }));
  const rest = PLACES.slice(1).map((place) => {
    const from = place.after === undefined ? BRANCHES[place.branch] : PLACES[place.after];
    const size = place.after === undefined ? BRANCH_SIZE : slideSize(from);
    return { ...joinSides(from, size, place, SLIDE_SIZE), branch: place.branch, main: false };
  });
  return [...main, ...rest];
}

/** A curve that leaves its topic horizontally, as points from start to end. */
export function curve({ start: [x1, y1], end: [x2, y2] }, steps = 32) {
  const middle = (x1 + x2) / 2;
  return Array.from({ length: steps + 1 }, (_, i) => {
    const t = i / steps;
    const s = 1 - t;
    const x = s ** 3 * x1 + 3 * s * s * t * middle + 3 * s * t * t * middle + t ** 3 * x2;
    const y = (s ** 3 + 3 * s * s * t) * y1 + (3 * s * t * t + t ** 3) * y2;
    return [x, y];
  });
}
