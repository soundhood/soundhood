// A download never writes a video's category or keywords as the genre. The PC passes the option from Rust, the phone
// from Kotlin; here the two are held together.
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => readFileSync(path.join(root, file), "utf8");
const RUST = read("core/src/ytdlp/args.rs");
const KOTLIN = read("app/src-tauri/plugins/soundhood-ytdl/android/src/main/java/com/mgmat/soundhood/ytdl/YtdlPlugin.kt");

const rust = RUST.match(/pub const NO_JUNK_GENRE: &str = "([^"]+)";/)?.[1];
const kotlin = KOTLIN.match(/val noJunkGenre = "([^"]+)"/)?.[1];

describe("the genre of a download", () => {
  it("leaves out the same fields on the phone and on the PC", () => {
    expect(rust).toBe(":(?P<categories>)(?P<tags>)");
    expect(kotlin).toBe(rust);
  });

  it("is passed on both, and both write the other tags as before", () => {
    const build = RUST.slice(RUST.indexOf("pub fn build("), RUST.indexOf("pub fn is_web_link("));
    expect(build).toMatch(/"--parse-metadata",\s*NO_JUNK_GENRE,/);
    expect(build).toContain('"--embed-metadata"');
    expect(KOTLIN).toContain('req.addCommands(listOf("--parse-metadata", noJunkGenre))');
    expect(KOTLIN).toContain('req.addOption("--embed-metadata")');
  });
});
