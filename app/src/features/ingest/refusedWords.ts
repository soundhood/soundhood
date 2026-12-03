// What the app says after YouTube turned a download away. Plain words, no host in here.
import type { RefusedView } from "../../lib/refusedWait";

export const REFUSED_TITLE = "YouTube refused the download";
export const STILL_REFUSED = "YouTube still refuses";
export const STILL_LATER = "Try again later.";
export const IN_QUEUE = "The link is in the download queue.";

/** When it goes on: "in 15 minutes". */
function nextTry(v: Extract<RefusedView, { phase: "waiting" }>): string {
  return v.held ? "next try when other work is done" : `next try in ${v.minutes} minute${v.minutes === 1 ? "" : "s"}`;
}

export function refusedTitle(v: RefusedView): string {
  return v.phase === "stopped" ? STILL_REFUSED : REFUSED_TITLE;
}

export function refusedText(v: RefusedView): string {
  if (v.phase === "stopped") return STILL_LATER;
  const next = nextTry(v);
  if (v.vpn === "on") return `Your VPN is on, and YouTube often refuses VPN addresses. Turn it off and the download goes on by itself, or wait: ${next}.`;
  return `YouTube is refusing this connection for now. N${next.slice(1)}.`;
}

/** The waiting link's line in Links waiting. */
export function refusedLine(v: RefusedView): string {
  return v.phase === "stopped" ? `${STILL_REFUSED}. ${STILL_LATER}` : `Refused by YouTube, ${nextTry(v)}`;
}
