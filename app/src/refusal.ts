// Whether YouTube turned a download away: its robot check ("Sign in to confirm you're not a bot") or its limit on
// requests. This rule decides in the app. The core has the same one (core/src/ytdlp/refusal.rs, errors.rs); the
// list in tools/screenshot/refusals.json holds the two together.

// What YouTube's refusals say, as `plain` leaves them.
const REFUSALS = [
  "http error 429",
  "session has been rate-limited",
  "session has been rate limited",
  "content isnt available, try again later",
  "content is not available, try again later",
  "confirm youre not a bot",
  "confirm you are not a bot",
  "ip is likely being blocked",
  "all player responses are invalid",
];

const YOUTUBE = ["youtube.com", "youtu.be", "youtube-nocookie.com", "youtubekids.com"];

/**
 * Small letters, and no apostrophe: YouTube's is typographic, and yt-dlp on Windows may print it in the local code
 * page, so that it arrives as another letter, as U+FFFD, as a question mark or not at all.
 */
function plain(message: string): string {
  return message.replace(/[^ -~]|['`?]/g, "").toLowerCase();
}

/** A link on one of YouTube's own hosts. */
export function isYouTubeLink(link: string): boolean {
  const m = link.trim().match(/^[^]*?:\/\/([^/?#\\]*)/);
  if (!m) return false;
  const host = m[1].slice(m[1].lastIndexOf("@") + 1).split(":")[0].replace(/\.+$/, "").toLowerCase();
  return YOUTUBE.some((d) => host === d || host.endsWith(`.${d}`));
}

/** True for a line of yt-dlp's own, an error, that says YouTube turned a download of `link` away. */
function refusalLine(link: string, line: string): boolean {
  if (!line.startsWith("ERROR:")) return false;
  // An error may name a file, and a file any song. What stands before the first path is yt-dlp's own.
  const own = plain(line).split(/[/\\]/)[0];
  if (!REFUSALS.some((r) => own.includes(r))) return false;
  // The site the line names, else the link's own.
  const site = line.slice("ERROR:".length).trim().match(/^\[([^\]]*)\]/)?.[1].toLowerCase();
  return site === undefined || site === "download" ? isYouTubeLink(link) : site.startsWith("youtube");
}

/** True when yt-dlp's own ERROR lines in `output`, a download of `link`, say that YouTube turned it away. */
export function refusedByYouTube(link: string, output: string): boolean {
  return String(output ?? "")
    .split("\n")
    .some((line) => refusalLine(link, line.trim()));
}

// What an ERROR line says when there is no way to the internet. The last one is the phone's own way out, which could not
// reach the site (LocalProxy.kt).
const NO_INTERNET = [
  "getaddrinfo failed",
  "failed to resolve",
  "name resolution",
  "name or service not known",
  "no address associated with hostname",
  "network is unreachable",
  "unreachable network",
  "unreachable host",
  "no route to host",
  "tunnel connection failed: 502",
];

/** True when one of yt-dlp's own ERROR lines in `output` says that there is no way to the internet. */
export function noInternet(output: string): boolean {
  return String(output ?? "")
    .split("\n")
    .some((line) => line.trim().startsWith("ERROR:") && NO_INTERNET.some((n) => line.toLowerCase().includes(n)));
}
