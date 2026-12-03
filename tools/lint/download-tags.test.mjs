// What a download takes out of a video's title, and that the video's description never gets into the song. The PC
// passes the options from Rust, the phone from Kotlin; here the two are held together, and the rule is tried out.
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => readFileSync(path.join(root, file), "utf8");
const RUST = read("core/src/ytdlp/args.rs");
const KOTLIN = read("app/src-tauri/plugins/soundhood-ytdl/android/src/main/java/com/mgmat/soundhood/ytdl/YtdlPlugin.kt");

const rustJunk = RUST.match(/pub const TITLE_JUNK: &str = r"([^"]+)";/)?.[1];
const kotlinJunk = KOTLIN.match(/val titleJunk = "([^"]+)"/)?.[1]?.replaceAll("\\\\", "\\");
const rustDescription = RUST.match(/pub const NO_DESCRIPTION: &str = "([^"]+)";/)?.[1];
const kotlinDescription = KOTLIN.match(/val noDescription = "([^"]+)"/)?.[1];
const build = RUST.slice(RUST.indexOf("pub fn build("), RUST.indexOf("pub fn is_web_link("));

describe("the title of a download", () => {
  it("is cleaned by the same rule on the phone and on the PC", () => {
    expect(rustJunk).toBeTruthy();
    expect(kotlinJunk).toBe(rustJunk);
    expect(KOTLIN).toContain('req.addCommands(listOf("--replace-in-metadata", "title", titleJunk, ""))');
    expect(build).toMatch(/"--replace-in-metadata",\s*"title",\s*TITLE_JUNK,\s*"",/);
  });

  // Python's "(?i)" at the start is JavaScript's flag.
  const rule = new RegExp(rustJunk.replace("(?i)", ""), "gi");
  const cleaned = (title) => title.replace(rule, "").replace(/\s{2,}/g, " ").trim();

  it("loses the brackets about the video", () => {
    for (const title of [
      "Glass (Official Video)",
      "Glass [Official Music Video] (4K)",
      "Glass (Lyrics)",
      "Glass (Lyric Video)",
      "Glass [HD]",
      "Glass (Audio)",
      "Glass (Visualizer)",
      "Glass (Full Album)",
      "Glass (Official Video Remastered)",
      "Glass (Official Video Version)",
      "Glass (Official Audio Version)",
      "Glass (Official Audio from the Extended Album)",
      "Glass (OFFICIAL VIDEO)",
    ]) {
      expect(cleaned(title), title).toBe("Glass");
    }
    expect(cleaned("Glass (Live) [Official Video]")).toBe("Glass (Live)");
    expect(cleaned("Glass (Orrin Tal Remix) (Official Audio)")).toBe("Glass (Orrin Tal Remix)");
  });

  it("keeps the brackets that name a version or are the title's own", () => {
    for (const title of [
      "Glass (Official Live Video)",
      "Glass (Live Video)",
      "Glass (Acoustic Video)",
      "Glass (Official Cover Video)",
      "Glass [Lyrics, Extended Mix]",
      "Glass (Extended Video Version)",
      "Glass (Official Cover Video Version)",
      "Glass (Orrin's Version, Official Video)",
      "Glass (Radio Edit Audio)",
      "Glass (Instrumental Audio)",
      "Glass (Half Full)",
      "Glass (Full Moon)",
      "Glass (Part 2)",
      "Glass (feat. Orrin Tal)",
    ]) {
      expect(cleaned(title), title).toBe(title);
    }
  });
});

describe("the description of a video", () => {
  it("is left out of the song on the phone and on the PC", () => {
    expect(rustDescription).toBe(":(?P<meta_description>)(?P<meta_synopsis>)");
    expect(kotlinDescription).toBe(rustDescription);
    expect(build).toMatch(/"--parse-metadata",\s*NO_DESCRIPTION,/);
    expect(KOTLIN).toContain('req.addCommands(listOf("--parse-metadata", noDescription))');
  });

  it("is the only thing left out: the link stays in the comment", () => {
    for (const source of [build, KOTLIN]) expect(source).not.toMatch(/meta_comment|meta_purl|webpage_url/);
  });
});
