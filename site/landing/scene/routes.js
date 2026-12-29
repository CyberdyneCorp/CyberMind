// How a connector runs between two cards. Every route is one cubic curve: four points as [x, y, z] in a flat list.
// Cards are { x, y, z, w, h }, as they are at this moment, so connectors follow while cards move.

import { LEAN } from "./layouts.js";
import { BACKBONE } from "./space.js";
import { mix, smooth } from "./steps.js";

const clamp = (value, low, high) => Math.min(high, Math.max(low, value));

function side(parent, child) {
  const towards = clamp((child.x - parent.x) / (parent.w / 2), -1, 1);
  const x0 = parent.x + (towards * parent.w) / 2;
  const x1 = child.x - (towards * child.w) / 2;
  const middle = (x0 + x1) / 2;
  return [x0, parent.y, parent.z, middle, parent.y, parent.z, middle, child.y, child.z, x1, child.y, child.z];
}

function down(parent, child) {
  const y0 = parent.y - parent.h / 2;
  const y1 = child.y + child.h / 2;
  const middle = (y0 + y1) / 2;
  return [parent.x, y0, parent.z, parent.x, middle, parent.z, child.x, middle, child.z, child.x, y1, child.z];
}

function straight(x0, y0, z0, x1, y1, z1) {
  const at = (t) => [x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, z0 + (z1 - z0) * t];
  return [...at(0), ...at(1 / 3), ...at(2 / 3), ...at(1)];
}

/** From one main topic of the timeline to the next. */
function chain(parent, child, previous) {
  const from = previous ?? parent;
  return straight(from.x + from.w / 2, from.y, from.z, child.x - child.w / 2, child.y, child.z);
}

function elbow(parent, child) {
  const x = parent.x - parent.w / 2 + 14;
  const y = parent.y + (Math.sign(child.y - parent.y) * parent.h) / 2;
  const corner = [x, child.y, child.z];
  return [x, y, parent.z, ...corner, ...corner, child.x - child.w / 2, child.y, child.z];
}

/** Up or down from the middle of the root and then to a branch, for upright screens. */
function trunk(parent, child) {
  const towards = Math.sign(child.x - parent.x);
  const x = parent.x + towards * 16;
  const y = parent.y + (Math.sign(child.y - parent.y) * parent.h) / 2;
  const corner = [x, child.y, child.z];
  return [x, y, parent.z, ...corner, ...corner, child.x - (towards * child.w) / 2, child.y, child.z];
}

function rib(parent, child) {
  const distance = Math.abs(child.y - parent.y);
  const edge = child.y - (Math.sign(child.y - parent.y) * child.h) / 2;
  return straight(child.x - distance * LEAN, parent.y, BACKBONE, child.x, edge, child.z);
}

function twig(parent, child) {
  // The leaf of a rib starts where the rib passes its height.
  const lean = Math.abs(parent.y - child.y) * LEAN;
  return straight(parent.x - lean, child.y, child.z, child.x - child.w / 2, child.y, child.z);
}

/** From a class to one of its parts. */
function link(parent, child) {
  if (Math.abs(child.y - parent.y) < 60) return side(parent, child);
  const x = parent.x + clamp((child.x - parent.x) * 0.2, -parent.w * 0.4, parent.w * 0.4);
  const y0 = parent.y - parent.h / 2;
  const y1 = child.y + child.h / 2;
  const middle = (y0 + y1) / 2;
  return [x, y0, parent.z, x, middle, parent.z, child.x, middle, child.z, child.x, y1, child.z];
}

/** Where the line from the middle of a card towards another one leaves the card. */
function leave(card, other) {
  const [x, y] = [other.x - card.x, other.y - card.y];
  const share = Math.min(card.w / 2 / Math.max(1, Math.abs(x)), card.h / 2 / Math.max(1, Math.abs(y)), 0.5);
  return [card.x + x * share, card.y + y * share, card.z];
}

/** The shortest way between two cards, while they travel to another form. */
const free = (parent, child) => straight(...leave(parent, child), ...leave(child, parent));

function none(parent, child) {
  const { x, y, z } = child;
  return [x, y, z, x, y, z, x, y, z, x, y, z];
}

const ROUTES = { side, down, chain, elbow, trunk, rib, twig, link, none };
/** The part of a change in which a connector lets go of its old route, and the same part for the new one. */
const LET_GO = 0.3;

/**
 * The connector between two cards on the way from one route to another. In between it is a plain line, so it holds on
 * to both cards wherever they are.
 */
export function route(from, to, amount, parent, child, previous) {
  const known = ROUTES[amount < 0.5 ? from : to](parent, child, previous);
  if (from === to) return known;
  const loose = smooth(Math.min(amount, 1 - amount) / LET_GO);
  if (loose === 0) return known;
  const line = free(parent, child);
  return known.map((value, index) => mix(value, line[index], loose));
}
