// The PC's host refuses a download without ffmpeg, and stops a fetch, in sentences the page knows by heart: the page
// turns the first (two of them, which start alike: with Get ffmpeg where Soundhood can get it, install it where it
// cannot) into the notice rather than an error. Here the host, the page and the mocked host of the screenshot suite are
// held to the same words.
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
    const first = constant(page, "export const FFMPEG_NEEDED_FIRST");
    expect(first).toBe("ffmpeg is needed first:");
    const unit = read("app/src/features/ingest/ffmpegWords.test.ts");
    for (const [rust, js] of [
      ["pub const NEEDED", "const FFMPEG_NEEDED"],
      ["pub const NEEDED_ON_PATH", "const FFMPEG_NEEDED_ON_PATH"],
    ]) {
      const words = constant(host, rust);
      expect(words?.startsWith(`${first} `)).toBe(true);
      expect(constant(mock, js)).toBe(words);
      expect(constant(unit, rust.replace("pub ", ""))).toBe(words);
    }
    // Get ffmpeg is named only where Soundhood can get it.
    expect(constant(host, "pub const NEEDED_ON_PATH")).not.toMatch(/Get ffmpeg/);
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
    const needed = start.indexOf("crate::ffmpeg::download_gate(");
    expect(needed).toBeGreaterThan(0);
    expect(needed).toBeLessThan(start.indexOf("create_dir_all"));
    expect(needed).toBeLessThan(start.indexOf(".spawn()"));
  });
});
