// Heights in the scene. The reader looks along z: the root stands in front, the leaves behind it, and all cast their
// shadows on the canvas at the back. So the parts of the map shift against each other when the camera turns.

export const DEPTH = [110, 60, 15];
export const CANVAS = -110;
export const THICKNESS = 13;
/** The backbone of the fishbone runs a little behind the root. */
export const BACKBONE = DEPTH[0] - 16;
/** Where a topic is held while it is dragged, in front of all others. */
export const HELD = 190;
