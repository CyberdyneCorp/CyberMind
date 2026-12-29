// The texts on the cards. All are drawn into one picture with a grid of cells: two cells for every card, its title and
// its name in the class diagram.

import { CanvasTexture, LinearFilter, LinearMipmapLinearFilter } from "three";

const SIZE = 2048;
const COLUMNS = 3;
const CELL = [682, 80];
/** Pixels of the picture for one unit of the scene. */
const SCALE = 2.6;
export const SLOTS = Math.floor((Math.floor(SIZE / CELL[1]) * COLUMNS) / 2);

const FONTS = [
  { size: 24, weight: 600, padding: [22, 16] },
  { size: 16, weight: 600, padding: [16, 10] },
  { size: 14, weight: 400, padding: [11, 6] },
];
const FAMILY = '"IBM Plex Sans", system-ui, sans-serif';
const font = ({ size, weight }, scale = 1) => `${weight} ${size * scale}px ${FAMILY}`;

export class Labels {
  #context;

  constructor(anisotropy) {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = SIZE;
    this.#context = canvas.getContext("2d");
    this.texture = new CanvasTexture(canvas);
    this.texture.flipY = false;
    this.texture.minFilter = LinearMipmapLinearFilter;
    this.texture.magFilter = LinearFilter;
    this.texture.anisotropy = anisotropy;
  }

  /** Shortens a text that is wider than a cell. */
  #fit(text, level) {
    const style = FONTS[level];
    this.#context.font = font(style);
    const fits = (each) => this.#context.measureText(each).width <= CELL[0] / SCALE - 4;
    if (fits(text)) return text;
    const letters = [...text];
    while (letters.length && !fits(`${letters.join("").trimEnd()}…`)) letters.pop();
    return `${letters.join("").trimEnd()}…`;
  }

  /** The size of a card for this text, `level` 0 for the root, 1 for main topics and 2 for the others. */
  measure(text, level) {
    const style = FONTS[level];
    const shown = this.#fit(text, level);
    const [x, y] = style.padding;
    return [this.#context.measureText(shown).width + 2 * x, style.size * 1.22 + 2 * y];
  }

  write(slot, title, member, level) {
    this.#draw(slot * 2, title, level);
    this.#draw(slot * 2 + 1, member, level);
    this.texture.needsUpdate = true;
  }

  #draw(cell, text, level) {
    const [x, y] = this.#corner(cell);
    const context = this.#context;
    const shown = this.#fit(text, level);
    context.fillStyle = "#000";
    context.fillRect(x, y, ...CELL);
    context.font = font(FONTS[level], SCALE);
    context.textAlign = "center";
    context.textBaseline = "alphabetic";
    context.fillStyle = "#fff";
    const baseline = y + CELL[1] / 2 + FONTS[level].size * SCALE * 0.35;
    context.fillText(shown, x + CELL[0] / 2, baseline, CELL[0] - 8);
  }

  #corner(cell) {
    return [(cell % COLUMNS) * CELL[0], Math.floor(cell / COLUMNS) * CELL[1]];
  }

  /** The middle of a cell in the texture, from 0 to 1. */
  center(cell) {
    const [x, y] = this.#corner(cell);
    return [(x + CELL[0] / 2) / SIZE, (y + CELL[1] / 2) / SIZE];
  }

  /** What shaders need: texture units for one scene unit, and half a cell in texture units. */
  get grid() {
    return [SCALE / SIZE, (CELL[0] / 2 - 2) / SIZE, (CELL[1] / 2 - 2) / SIZE];
  }

  dispose() {
    this.texture.dispose();
  }
}
