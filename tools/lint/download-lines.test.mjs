// The phone decides which files a download brought in Kotlin, the PC in Rust. The Rust rule has the tests; here the
// two lists of yt-dlp lines are held together, and Kotlin is kept from going back to file times.
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => readFileSync(path.join(root, file), "utf8");
const KOTLIN = "app/src-tauri/plugins/soundhood-ytdl/android/src/main/java/com/mgmat/soundhood/ytdl";

const STRING = '"((?:[^"\\\\]|\\\\.)*)"';
/** The pairs of strings in the list that starts at `from`, as [before, after]. */
function pairs(source, from, between, end) {
  const list = source.slice(source.indexOf(from));
  const body = list.slice(0, list.indexOf(end));
  return [...body.matchAll(new RegExp(STRING + between + STRING, "g"))].map((m) => [m[1], m[2]]);
}

describe("the lines that name a downloaded file", () => {
  it("are the same on the phone and on the PC", () => {
    const rust = pairs(read("core/src/ytdlp/files.rs"), "pub const SAYS", ",\\s*", "];");
    const kotlin = pairs(read(`${KOTLIN}/DownloadFiles.kt`), "private val SAYS", "\\s+to\\s+", "\n  )");
    expect(rust.length).toBeGreaterThan(5);
    expect(kotlin).toEqual(rust);
  });

  it("are told to the page also when the download failed, so that what came gets its titles", () => {
    const desktop = read("app/src-tauri/src/download.rs");
    const end = desktop.slice(desktop.indexOf("CommandEvent::Terminated"), desktop.indexOf('"ytdlp:done", code'));
    expect(end).toContain('emit("ytdlp:files", files)');
    expect(end).not.toMatch(/if code/);
    const plugin = read(`${KOTLIN}/YtdlPlugin.kt`);
    const caught = plugin.slice(plugin.indexOf("catch (e: YoutubeDL.CanceledException)"), plugin.indexOf("fun cancel(invoke"));
    expect(caught.match(/endedEarly\(/g)).toHaveLength(2);
    expect(caught).not.toContain("invoke.reject");
  });

  it("decide on the phone, not the files' times alone", () => {
    const plugin = read(`${KOTLIN}/YtdlPlugin.kt`);
    expect(plugin).toContain("DownloadFiles.claimed(");
    expect(plugin).not.toMatch(/lastModified\(\)\s*>=/);
  });
});
