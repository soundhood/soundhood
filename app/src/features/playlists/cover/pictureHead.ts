// How large a picture is, read from the first bytes of its file, before anything is decoded: a small file can unpack
// to gigabytes. JPEG (turned by its EXIF note or not), PNG, GIF, WebP and BMP; null for anything else. Pure.
import type { Size } from "./crop";

/** How much of a file is looked at: the notes a camera puts in front are well below it. */
export const HEAD_BYTES = 512 * 1024;

/** The size the picture has when it is shown, or null when its first bytes do not say. */
export function pictureSize(b: Uint8Array): Size | null {
  const size = jpeg(b) ?? png(b) ?? gif(b) ?? webp(b) ?? bmp(b);
  return size && size.width > 0 && size.height > 0 ? size : null;
}

const be16 = (b: Uint8Array, i: number) => (b[i] << 8) | b[i + 1];
const le16 = (b: Uint8Array, i: number) => b[i] | (b[i + 1] << 8);
const be32 = (b: Uint8Array, i: number) => be16(b, i) * 65536 + be16(b, i + 2);
const le32 = (b: Uint8Array, i: number) => le16(b, i) + le16(b, i + 2) * 65536;
const is = (b: Uint8Array, i: number, text: string) => [...text].every((c, n) => b[i + n] === c.charCodeAt(0));

function jpeg(b: Uint8Array): Size | null {
  if (b[0] !== 0xff || b[1] !== 0xd8) return null;
  let turned = false;
  let i = 2;
  while (i + 4 <= b.length) {
    if (b[i] !== 0xff) return null;
    while (b[i + 1] === 0xff) i++;
    const marker = b[i + 1];
    const len = be16(b, i + 2);
    if (len < 2) return null;
    if (marker === 0xe1 && is(b, i + 4, "Exif\0\0")) turned = turnedBy(b, i + 10, Math.min(b.length, i + 2 + len));
    // A frame header: every SOF but the tables that share its range.
    if (marker >= 0xc0 && marker <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(marker)) {
      if (i + 9 > b.length) return null;
      const [height, width] = [be16(b, i + 5), be16(b, i + 7)];
      return turned ? { width: height, height: width } : { width, height };
    }
    if (marker === 0xda || marker === 0xd9) return null;
    i += 2 + len;
  }
  return null;
}

/** Whether the EXIF note at `at` turns the picture by a quarter (orientation 5 to 8). */
function turnedBy(b: Uint8Array, at: number, end: number): boolean {
  if (at + 8 > end) return false;
  const little = is(b, at, "II");
  if (!little && !is(b, at, "MM")) return false;
  const u16 = little ? le16 : be16;
  const u32 = little ? le32 : be32;
  const dir = at + u32(b, at + 4);
  if (dir + 2 > end) return false;
  const n = u16(b, dir);
  for (let k = 0; k < n; k++) {
    const entry = dir + 2 + k * 12;
    if (entry + 12 > end) return false;
    if (u16(b, entry) === 0x0112) {
      const way = u16(b, entry + 8);
      return way >= 5 && way <= 8;
    }
  }
  return false;
}

function png(b: Uint8Array): Size | null {
  if (b.length < 24 || b[0] !== 0x89 || !is(b, 1, "PNG\r\n") || !is(b, 12, "IHDR")) return null;
  return { width: be32(b, 16), height: be32(b, 20) };
}

function gif(b: Uint8Array): Size | null {
  if (b.length < 10 || !(is(b, 0, "GIF87a") || is(b, 0, "GIF89a"))) return null;
  return { width: le16(b, 6), height: le16(b, 8) };
}

function webp(b: Uint8Array): Size | null {
  if (b.length < 30 || !is(b, 0, "RIFF") || !is(b, 8, "WEBP")) return null;
  if (is(b, 12, "VP8 ")) return { width: le16(b, 26) & 0x3fff, height: le16(b, 28) & 0x3fff };
  if (is(b, 12, "VP8L")) {
    const n = le32(b, 21);
    return { width: (n & 0x3fff) + 1, height: (Math.floor(n / 16384) & 0x3fff) + 1 };
  }
  if (is(b, 12, "VP8X")) {
    const u24 = (i: number) => le16(b, i) + b[i + 2] * 65536;
    return { width: u24(24) + 1, height: u24(27) + 1 };
  }
  return null;
}

function bmp(b: Uint8Array): Size | null {
  if (b.length < 26 || !is(b, 0, "BM")) return null;
  // The height is negative in a file that is stored from the top.
  return { width: Math.abs(le32(b, 18) | 0), height: Math.abs(le32(b, 22) | 0) };
}
