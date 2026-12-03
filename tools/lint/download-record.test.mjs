// A link YouTube refused half way is tried again, and the songs that came are left alone: yt-dlp is given the record of
// them. The PC does it in Rust, the phone in Kotlin; here the two are held together, and to what they tell the page.
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => readFileSync(path.join(root, file), "utf8");
const KOTLIN = "app/src-tauri/plugins/soundhood-ytdl/android/src/main/java/com/mgmat/soundhood/ytdl";
const args = read("core/src/ytdlp/args.rs");
const host = read("app/src-tauri/src/download.rs");
const plugin = read(`${KOTLIN}/YtdlPlugin.kt`);

describe("the record of the songs a link has brought", () => {
  it("is given to yt-dlp on the PC and the phone, and only when the page sends one", () => {
    expect(args).toMatch(/if let Some\(record\) = &a\.record \{\s*argv\.push\("--download-archive"/);
    expect(host).toContain("args.done.as_deref().and_then(");
    expect(plugin).toMatch(/val record = args\.done\?\.let \{ DownloadRecord\.begin\(/);
    expect(plugin).toContain('record?.let { req.addOption("--download-archive", it.absolutePath) }');
  });

  it("is told to the page before the end, also when the download failed, with the files it brought", () => {
    const end = host.slice(host.indexOf("CommandEvent::Terminated"));
    const at = ["ytdlp:files", "ytdlp:record", "ytdlp:done"].map((e) => end.indexOf(`emit("${e}"`));
    expect(at.every((i) => i > 0)).toBe(true);
    expect([...at].sort((a, b) => a - b)).toEqual(at);
    expect(end).not.toMatch(/if code == 0/);
    expect(plugin).toMatch(/catch \(e: YoutubeDLException\)[^}]*invoke\.resolve\(result\(1, ""\)\.apply \{ put\("error", words\) \}\)/s);
  });

  it("does not stay on the disk", () => {
    expect(host).toContain("std::fs::remove_file(record)");
    expect(plugin).toMatch(/finally \{\s*record\?\.delete\(\)/);
  });
});
