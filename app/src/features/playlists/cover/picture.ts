// A picture on its way to a playlist cover: read and checked (readPicture), drawn as the square that shows (draw), and
// made into the JPEG that is kept (jpegOf). Drawing it anew leaves everything else of the file behind, the place and
// time a camera wrote into it above all. The file itself is only read.
import { COVER_SIDE, drawnSide, MIN_SIDE, shrunk, squareOf, type Size } from "./crop";
import { HEAD_BYTES, pictureSize } from "./pictureHead";

/** A picture ready to be drawn; `close` lets go of its memory. */
export interface Picture extends Size {
  bitmap: ImageBitmap;
}

/** Why a picture is not taken, in plain words. */
export class PictureError extends Error {}

const MAX_FILE = 64 * 1024 * 1024;
/** What is decoded at most, for the memory of a phone. A camera's modes above it (108, 200 million) are refused. */
const MAX_PIXELS = 80_000_000;
/** What the core takes at most (core/src/playlist/covers.rs, MAX_BYTES). */
const MAX_BYTES = 2 * 1024 * 1024;

const EMPTY = "The picture is empty.";
const UNREADABLE = "The app cannot read this picture. Choose a JPEG, PNG or WebP picture.";
const TOO_LARGE = "The picture is too large. Choose one with fewer than 80 million pixels.";
const TOO_SMALL = `The picture is too small. Choose one of at least ${MIN_SIDE} x ${MIN_SIDE} pixels.`;

/** Reads a picture, turned the way its camera held it, no larger than a cover needs. */
export async function readPicture(file: Blob): Promise<Picture> {
  if (file.size === 0) throw new PictureError(EMPTY);
  if (file.size > MAX_FILE) throw new PictureError(TOO_LARGE);
  let size: Size | null;
  try {
    size = await sizeOf(file);
  } catch {
    throw new PictureError(UNREADABLE); // gone, or not to be opened
  }
  if (size && size.width * size.height > MAX_PIXELS) throw new PictureError(TOO_LARGE);
  let bitmap: ImageBitmap;
  try {
    bitmap = await decode(file, size);
  } catch {
    throw new PictureError(UNREADABLE);
  }
  const { width, height } = bitmap;
  if (Math.min(width, height) < MIN_SIDE) {
    bitmap.close();
    throw new PictureError(TOO_SMALL);
  }
  return { bitmap, width, height };
}

async function sizeOf(file: Blob): Promise<Size | null> {
  const head = new Uint8Array(await file.slice(0, HEAD_BYTES).arrayBuffer());
  const size = pictureSize(head);
  // A camera can put more in front of a JPEG's size (a preview, its own notes) than the head holds.
  if (size || file.size <= HEAD_BYTES || head[0] !== 0xff || head[1] !== 0xd8) return size;
  return pictureSize(new Uint8Array(await file.arrayBuffer()));
}

async function decode(file: Blob, size: Size | null): Promise<ImageBitmap> {
  const upright: ImageBitmapOptions = { imageOrientation: "from-image" };
  const small = size && shrunk(size);
  if (!size || !small) return createImageBitmap(file, upright);
  // Only the width, so the proportions are the picture's own.
  const bitmap = await createImageBitmap(file, { ...upright, resizeWidth: small.width, resizeQuality: "high" });
  const off = bitmap.width / bitmap.height / (size.width / size.height);
  if (off > 0.98 && off < 1.02) return bitmap;
  // Turned after it was made smaller, or turned by a note that was not read: at its full size, then.
  bitmap.close();
  return createImageBitmap(file, upright);
}

/** Draws the square of `picture` that shows at `pos` onto `canvas`, at the size it is kept. */
export function draw(canvas: HTMLCanvasElement, picture: Picture, pos: number): void {
  const side = drawnSide(picture);
  if (canvas.width !== side || canvas.height !== side) {
    canvas.width = side;
    canvas.height = side;
  }
  const c = canvas.getContext("2d");
  if (!c) return;
  const q = squareOf(picture, pos);
  // Behind a picture that is see-through: the canvas of the app.
  c.fillStyle = getComputedStyle(document.documentElement).getPropertyValue("--bg-0").trim();
  c.fillRect(0, 0, side, side);
  c.imageSmoothingQuality = "high";
  c.drawImage(picture.bitmap, q.x, q.y, q.side, q.side, 0, 0, side, side);
}

/** The cover as it is kept: what `draw` drew, as a JPEG. */
export async function jpegOf(picture: Picture, pos: number): Promise<Blob> {
  const canvas = document.createElement("canvas");
  draw(canvas, picture, pos);
  for (const quality of [0.88, 0.75, 0.6]) {
    const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/jpeg", quality));
    if (blob && blob.type === "image/jpeg" && blob.size > 0 && blob.size <= MAX_BYTES) return blob;
  }
  throw new PictureError(`The picture could not be made into a cover of ${COVER_SIDE} x ${COVER_SIDE} pixels.`);
}

/** A file's bytes as base64, the way the host takes a picture. */
export function base64Of(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).split(",")[1] ?? "");
    reader.onerror = () => reject(reader.error ?? new Error("not read"));
    reader.readAsDataURL(blob);
  });
}
