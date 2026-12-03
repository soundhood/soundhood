// What the app says after YouTube turned a download away. Plain words, no host in here.
import type { RefusedView } from "../../lib/refusedWait";

export const REFUSED_TITLE = "YouTube refused the download";
export const STILL_REFUSED = "YouTube still refuses";
export const STILL_LATER = "Try again later.";
export const IN_QUEUE = "The link is in the download queue.";
/** Over a sheet, which hides the notice. */
export const REFUSED_WAITS = `${REFUSED_TITLE}. It waits and tries again.`;

type Waiting = Extract<RefusedView, { phase: "waiting" }>;

/** When it goes on: "in 15 minutes". */
function nextTry(v: Waiting): string {
  return v.held ? "next try when other work is done" : `next try in ${v.minutes} minute${v.minutes === 1 ? "" : "s"}`;
}

export function refusedTitle(v: RefusedView): string {
  return v.phase === "stopped" ? STILL_REFUSED : REFUSED_TITLE;
}

/** `isMobile`: on the phone an ad blocker or a firewall may count as a VPN too. */
export function refusedText(v: RefusedView, isMobile: boolean): string {
  if (v.phase === "stopped") return STILL_LATER;
  const next = nextTry(v);
  const Next = `N${next.slice(1)}`;
  if (v.noInternet) return `No internet just now. ${Next}.`;
  if (v.vpn === "on") {
    const on = isMobile ? "A VPN or an app like one is on" : "Your VPN is on";
    return `${on}, and YouTube often refuses VPN addresses. Turn it off and the download goes on by itself, or wait: ${next}.`;
  }
  if (v.vpn === "off" && v.hadVpn && !v.held) return "The VPN is off. The download goes on in a few seconds.";
  const unsure = v.vpn === "unknown" && v.hadVpn ? "VPN off? Press Try now. " : "";
  return `YouTube is refusing this connection for now. ${unsure}${Next}.`;
}

/** What is read out again when it changes: never the minutes alone. */
export function refusedSay(v: RefusedView): string {
  return v.phase === "stopped" ? `${v.serial} stopped` : `${v.serial} ${v.vpn} ${v.held} ${v.hadVpn} ${v.noInternet}`;
}

/** The waiting link's line in Links waiting. */
export function refusedLine(v: RefusedView): string {
  if (v.phase === "stopped") return `${STILL_REFUSED}. ${STILL_LATER}`;
  return `${v.noInternet ? "No internet" : "Refused by YouTube"}, ${nextTry(v)}`;
}
