// The size of a picture from its first bytes (pictureHead.ts): every kind it knows, turned or not, and files cut anywhere.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { pictureSize } from "./pictureHead";

const text = (s: string) => [...s].map((c) => c.charCodeAt(0));
const bytes = (...parts: (number | string | number[])[]) => new Uint8Array(parts.flatMap((p) => (typeof p === "string" ? text(p) : p)));
const be = (n: number, size: number) => Array.from({ length: size }, (_, i) => Math.floor(n / 256 ** (size - 1 - i)) & 255);
const le = (n: number, size: number) => be(n, size).reverse();

const SOI = [0xff, 0xd8];
const APP0 = [0xff, 0xe0, 0, 4, 0, 0];
const frame = (w: number, h: number, marker = 0xc0) => [0xff, marker, 0, 11, 8, ...be(h, 2), ...be(w, 2), 1, 1, 0x11, 0];

/** An APP1 with an EXIF note that holds an orientation, little or big endian. */
function exif(way: number, little: boolean) {
  const n = little ? le : be;
  const tiff = [...text(little ? "II" : "MM"), ...n(42, 2), ...n(8, 4), ...n(2, 2), ...n(0x010f, 2), ...n(2, 2), ...n(4, 4), 65, 0, 0, 0];
  const body = [...text("Exif\0\0"), ...tiff, ...n(0x0112, 2), ...n(3, 2), ...n(1, 4), ...n(way, 2), 0, 0];
  return [0xff, 0xe1, ...be(body.length + 2, 2), ...body];
}

describe("the size of a picture from its first bytes", () => {
  it("JPEG: the frame header, after notes and fill bytes", () => {
    expect(pictureSize(bytes(SOI, APP0, frame(4000, 3000)))).toEqual({ width: 4000, height: 3000 });
    expect(pictureSize(bytes(SOI, [0xff, 0xff], APP0, frame(640, 480, 0xc2)))).toEqual({ width: 640, height: 480 });
  });

  it("JPEG: turned by its EXIF note, in either byte order", () => {
    for (const little of [true, false]) {
      for (const way of [1, 2, 3, 4]) expect(pictureSize(bytes(SOI, exif(way, little), frame(40, 30)))).toEqual({ width: 40, height: 30 });
      for (const way of [5, 6, 7, 8]) expect(pictureSize(bytes(SOI, exif(way, little), frame(40, 30)))).toEqual({ width: 30, height: 40 });
    }
  });

  it("PNG, GIF, WebP and BMP", () => {
    expect(pictureSize(bytes(0x89, "PNG\r\n\u001a\n", be(13, 4), "IHDR", be(70000, 4), be(20, 4)))).toEqual({ width: 70000, height: 20 });
    expect(pictureSize(bytes("GIF89a", le(300, 2), le(200, 2)))).toEqual({ width: 300, height: 200 });
    const riff = (kind: string) => ["RIFF", le(99, 4), "WEBP", kind, le(9, 4)] as const;
    expect(pictureSize(bytes(...riff("VP8 "), [0, 0, 0, 0x9d, 1, 0x2a], le(400, 2), le(300, 2)))).toEqual({ width: 400, height: 300 });
    expect(pictureSize(bytes(...riff("VP8L"), [0x2f], le(399 + 299 * 16384, 4), [0, 0, 0, 0, 0]))).toEqual({ width: 400, height: 300 });
    expect(pictureSize(bytes(...riff("VP8X"), [0, 0, 0, 0], le(399, 3), le(299, 3)))).toEqual({ width: 400, height: 300 });
    expect(pictureSize(bytes("BM", le(0, 16), le(800, 4), le(0x100000000 - 600, 4)))).toEqual({ width: 800, height: 600 });
  });

  it("says nothing of what it does not know, and never trips over a cut file", () => {
    for (const none of ["", "not a picture", "GIF89a", "BM", "RIFF1234WEBPVP9 and more and more and more"]) expect(pictureSize(bytes(none))).toBeNull();
    expect(pictureSize(bytes(SOI, frame(0, 30)))).toBeNull();
    expect(pictureSize(bytes(SOI, [0xff, 0xda, 0, 2], frame(40, 30)))).toBeNull();
    expect(pictureSize(bytes(SOI, [0xff, 0xe0, 0, 0], frame(40, 30)))).toBeNull();
    const whole = bytes(SOI, exif(6, true), frame(40, 30));
    for (let n = 0; n < whole.length - 3; n++) expect(() => pictureSize(whole.slice(0, n))).not.toThrow();
  });
});
