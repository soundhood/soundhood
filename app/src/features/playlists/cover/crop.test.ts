// The sums of the crop (crop.ts): the square that shows, the drag and the arrow keys, the sizes it is read and drawn at.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { axisOf, CENTRED, COVER_SIDE, drawnSide, dragged, keyed, shrunk, squareOf, STEP } from "./crop";

const wide = { width: 1600, height: 1000 };
const tall = { width: 900, height: 1800 };
const square = { width: 700, height: 700 };

describe("the square that shows", () => {
  it("is in the middle to begin with, and at the ends at 0 and 1", () => {
    expect(squareOf(wide, CENTRED)).toEqual({ x: 300, y: 0, side: 1000 });
    expect(squareOf(wide, 0)).toEqual({ x: 0, y: 0, side: 1000 });
    expect(squareOf(wide, 1)).toEqual({ x: 600, y: 0, side: 1000 });
    expect(squareOf(tall, CENTRED)).toEqual({ x: 0, y: 450, side: 900 });
    expect(squareOf(tall, 1)).toEqual({ x: 0, y: 900, side: 900 });
    expect(squareOf(square, 0.9)).toEqual({ x: 0, y: 0, side: 700 });
  });

  it("never leaves the picture, whatever the position and the size", () => {
    for (const size of [wide, tall, square, { width: 1, height: 9999 }, { width: 101, height: 100 }]) {
      for (const pos of [-3, 0, 0.3333, 0.5, 0.999, 1, 7]) {
        const q = squareOf(size, pos);
        expect(Number.isInteger(q.x) && Number.isInteger(q.y)).toBe(true);
        expect(q.x >= 0 && q.y >= 0 && q.x + q.side <= size.width && q.y + q.side <= size.height).toBe(true);
      }
    }
  });

  it("moves one way only", () => {
    expect([axisOf(wide), axisOf(tall), axisOf(square)]).toEqual(["x", "y", null]);
  });

  it("is drawn at 1024 at most and never larger than it is", () => {
    expect(drawnSide({ width: 4000, height: 3000 })).toBe(COVER_SIDE);
    expect(drawnSide(wide)).toBe(1000);
    expect(drawnSide({ width: 64, height: 500 })).toBe(64);
  });
});

describe("moving it", () => {
  it("follows the pointer: the picture goes where it is dragged", () => {
    // 1000 px of the picture are 200 px of the preview, so 600 hidden px are 120.
    expect(dragged(wide, 0.5, 60, 0, 200)).toBeCloseTo(0);
    expect(dragged(wide, 0.5, -60, 0, 200)).toBeCloseTo(1);
    expect(dragged(wide, 0.5, -12, 99, 200)).toBeCloseTo(0.6);
    expect(dragged(tall, 0.5, 99, 20, 200)).toBeCloseTo(0.4);
    expect(dragged(wide, 0.2, 5000, 0, 200)).toBe(0);
    expect(dragged(wide, 0.2, -5000, 0, 200)).toBe(1);
    expect(dragged(square, 0.5, 50, 50, 200)).toBe(0.5);
    expect(dragged(wide, 0.5, 50, 0, 0)).toBe(0.5);
  });

  it("goes the way of the arrow, one step a press, and to the ends with Home and End", () => {
    expect(keyed(wide, 0.5, "ArrowRight")).toBeCloseTo(0.5 - STEP);
    expect(keyed(wide, 0.5, "ArrowLeft")).toBeCloseTo(0.5 + STEP);
    expect(keyed(wide, 0.5, "ArrowUp")).toBeNull();
    expect(keyed(tall, 0.5, "ArrowDown")).toBeCloseTo(0.5 - STEP);
    expect(keyed(tall, 0.5, "ArrowUp")).toBeCloseTo(0.5 + STEP);
    expect(keyed(tall, 0.5, "ArrowLeft")).toBeNull();
    expect(keyed(tall, 0.5, "Home")).toBe(0);
    expect(keyed(tall, 0.5, "End")).toBe(1);
    expect(keyed(wide, 0.01, "ArrowRight")).toBe(0);
    expect(keyed(wide, 0.99, "ArrowLeft")).toBe(1);
    expect(keyed(wide, 0.5, "Enter")).toBeNull();
    expect(keyed(square, 0.5, "ArrowLeft")).toBeNull();
    expect(keyed(square, 0.5, "Home")).toBeNull();
  });
});

describe("a large picture", () => {
  it("is read so small that its shorter side is 1024", () => {
    expect(shrunk({ width: 4000, height: 3000 })).toEqual({ width: 1366, height: 1024 });
    expect(shrunk({ width: 3000, height: 4000 })).toEqual({ width: 1024, height: 1366 });
    expect(shrunk({ width: 5000, height: 1024 })).toBeNull();
    expect(shrunk(square)).toBeNull();
  });
});
