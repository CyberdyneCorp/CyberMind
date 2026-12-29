// The colours of the scene, read from the tokens of the stage. As [red, green, blue] from 0 to 1, for shaders that
// write them out unchanged.

import { ROOT, isLeaf } from "./outline.js";

function readColor(style, name) {
  const hex = style.getPropertyValue(name).trim();
  return [1, 3, 5].map((start) => parseInt(hex.slice(start, start + 2), 16) / 255);
}

const mix = (from, to, amount) => from.map((value, index) => value + (to[index] - value) * amount);

export function readPalette(element) {
  const style = getComputedStyle(element);
  const read = (name) => readColor(style, name);
  const stage = read("--stage");
  const deep = read("--stage-deep");
  const ink = read("--stage-ink");
  const white = read("--on-stage");
  const branches = [1, 2, 3, 4, 5].map((number) => read(`--stage-${number}`));

  /** The colours of a card: its front, its edge, its text and its connector. */
  function card(topic) {
    if (topic.id === ROOT) return { fill: white, edge: branches[0], text: ink, line: white };
    const line = branches[topic.color];
    if (isLeaf(topic)) return { fill: deep, edge: mix(line, stage, 0.45), text: line, line };
    return { fill: line, edge: mix(line, ink, 0.35), text: ink, line };
  }

  return { card, stage, glow: white, shadow: mix(deep, ink, 0.6) };
}
