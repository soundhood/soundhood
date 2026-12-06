// The PC's host refuses a download without ffmpeg, and stops a fetch, in sentences the page knows by heart: the page
// turns the first into the notice with Get ffmpeg rather than an error. Here the host, the page and the mocked host of
// the screenshot suite are held to the same words.
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => readFileSync(path.join(root, file), "utf8");
/** The string a Rust or JavaScript constant `name` is set to. */
function constant(source, name) {
  const m = source.match(new RegExp(`${name}(?::\\s*&str)?\\s*=\\s*"((?:[^"\\\\]|\\\\.)*)"`));
  return m?.[1];
}

describe("ffmpeg's words", () => {
  const host = read("app/src-tauri/src/ffmpeg.rs");
  const page = read("app/src/features/ingest/ffmpegWords.ts");
  const mock = read("tools/screenshot/mock-entry.mjs");

  it("a download refused for want of ffmpeg", () => {
    const words = constant(host, "pub const NEEDED");
    expect(words).toMatch(/^ffmpeg is needed first/);
    expect(constant(page, "export const FFMPEG_NEEDED")).toBe(words);
    expect(constant(mock, "const FFMPEG_NEEDED")).toBe(words);
  });

  it("a fetch the user stopped", () => {
    const words = constant(host, "const STOPPED");
    expect(words).toBe("Stopped. Nothing was installed.");
    expect(constant(page, "export const FFMPEG_STOPPED")).toBe(words);
    expect(constant(mock, "const FFMPEG_STOPPED")).toBe(words);
  });

  it("the download asks for ffmpeg before anything runs or is made on disk", () => {
    const desktop = read("app/src-tauri/src/download.rs");
    const start = desktop.slice(desktop.indexOf("pub fn start("));
    const needed = start.indexOf("crate::ffmpeg::NEEDED");
    expect(needed).toBeGreaterThan(0);
    expect(needed).toBeLessThan(start.indexOf("create_dir_all"));
    expect(needed).toBeLessThan(start.indexOf(".spawn()"));
  });
});
