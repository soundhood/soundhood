Fake upstream releases for the sidecar manager tests (`core/tests/tools_sidecars.rs`). The tests
serve this tree from an in-process HTTP server on 127.0.0.1 and point `sidecars::fetch` at it,
so the paths mirror GitHub's release download URLs:

- `yt-dlp/yt-dlp/releases/download/<version>/{yt-dlp.exe, yt-dlp_linux, yt-dlp_macos, SHA2-256SUMS}`
  for 2099.12.31 (above the pinned minimum) and 2020.01.01 (below it).
- `denoland/deno/releases/download/v9.9.9/deno-<triple>.zip` + `.zip.sha256sum`: the Windows
  checksum file is PowerShell `Get-FileHash` output (CRLF, upper-case hex), the Linux one is
  coreutils format, as deno publishes them.
- `FFmpeg-Builds/FFmpeg-Builds/releases/download/autobuild-2099-12-31-00-00/` with one
  `checksums.sha256` (coreutils format, as FFmpeg-Builds publishes it) for four archives laid out
  like the real ones (`<name>/bin/...`, plus a licence, ffplay, docs, import libraries, presets and a
  library link that are never taken out):
  - `ffmpeg-test-win64-lgpl-shared.zip`: ffmpeg.exe, ffprobe.exe and two DLLs, as a shared Windows build;
  - `ffmpeg-test-linux64-lgpl.tar.xz`: ffmpeg and ffprobe, as a static Linux build (GNU tar, xz with CRC64);
  - `ffmpeg-twice-linux64-lgpl.tar.xz`: `bin/ffmpeg` twice (refused);
  - `ffmpeg-link-linux64-lgpl.tar.xz`: `bin/ffprobe` as a link out of the folder (refused).

Every "binary" is a one-line text file; nothing here is executable. The zips were written with
Python's `zipfile` (fixed timestamp, deflate), the tars with Python's `tarfile` and `lzma` (fixed
time, owner 0, preset 6); `.gitattributes` keeps every byte exact.
