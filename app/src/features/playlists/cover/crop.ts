// The sums of a playlist cover's crop: which square of a picture shows, and how a drag or an arrow key moves the
// picture in it. `pos` runs from 0 (the left or top end shows) to 1 (the right or bottom end). Pure, no DOM.

export interface Size {
  width: number;
  height: number;
}

export interface Square {
  x: number;
  y: number;
  side: number;
}

/** The longest side a cover is drawn at. */
export const COVER_SIDE = 1024;
/** The shortest side the core takes (core/src/playlist/covers.rs, MIN_SIDE). */
export const MIN_SIDE = 64;
/** In the middle: where every picture starts. */
export const CENTRED = 0.5;
/** How far one press of an arrow key moves the picture. */
export const STEP = 0.05;

const within = (pos: number) => Math.min(1, Math.max(0, pos));

/** The way a picture can move in the square; null when it is square itself. */
export function axisOf({ width, height }: Size): "x" | "y" | null {
  return width > height ? "x" : height > width ? "y" : null;
}

/** The square of the picture that shows. */
export function squareOf(size: Size, pos: number): Square {
  const side = Math.min(size.width, size.height);
  const off = Math.round((Math.max(size.width, size.height) - side) * within(pos));
  return axisOf(size) === "x" ? { x: off, y: 0, side } : { x: 0, y: axisOf(size) === "y" ? off : 0, side };
}

/** The side the square is drawn at: never larger than the picture has it. */
export function drawnSide(size: Size): number {
  return Math.min(COVER_SIDE, size.width, size.height);
}

/** The position after a drag of `dx`, `dy` px over a preview `view` px wide: the picture follows the pointer. */
export function dragged(size: Size, pos: number, dx: number, dy: number, view: number): number {
  const axis = axisOf(size);
  const side = Math.min(size.width, size.height);
  if (!axis || view <= 0) return pos;
  // What of the picture is out of sight, in px of the preview.
  const hidden = ((Math.max(size.width, size.height) - side) * view) / side;
  return within(pos - (axis === "x" ? dx : dy) / hidden);
}

/** The position after an arrow key, Home or End; null for a key that does not move this picture. */
export function keyed(size: Size, pos: number, key: string): number | null {
  const axis = axisOf(size);
  if (!axis) return null;
  // The picture moves the way of the arrow, as it does under a finger.
  if (key === (axis === "x" ? "ArrowRight" : "ArrowDown")) return within(pos - STEP);
  if (key === (axis === "x" ? "ArrowLeft" : "ArrowUp")) return within(pos + STEP);
  if (key === "Home") return 0;
  if (key === "End") return 1;
  return null;
}

/** `size` made so small that its shorter side is `COVER_SIDE`; null when it is not larger than that. */
export function shrunk(size: Size): Size | null {
  const side = Math.min(size.width, size.height);
  if (side <= COVER_SIDE) return null;
  const by = COVER_SIDE / side;
  return { width: Math.ceil(size.width * by), height: Math.ceil(size.height * by) };
}
