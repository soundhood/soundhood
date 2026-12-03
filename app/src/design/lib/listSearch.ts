// Which entries of an open list the text typed in its search field leaves. Pure, no React.

/** Case, accents, spaces, hyphens and other signs do not count, and "&" is "and". */
function plain(text: string): string {
  return text
    .toLowerCase()
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .replace(/&/g, "and")
    .replace(/[^\p{L}\p{N}]/gu, "");
}

/**
 * The places in `labels` whose label holds every word of `text`, or that have another name (`others`) which starts
 * with it; all of them while nothing is typed.
 */
export function foundIn(labels: readonly string[], text: string, others?: (i: number) => readonly string[] | undefined): number[] {
  const words = text.split(/\s+/).map(plain).filter(Boolean);
  const whole = plain(text);
  // Signs alone ("?") are text too: nothing holds them.
  if (words.length === 0 && text.trim()) return [];
  const all = labels.map((_, i) => i);
  if (words.length === 0) return all;
  return all.filter((i) => words.every((w) => plain(labels[i]).includes(w)) || others?.(i)?.some((o) => plain(o).startsWith(whole)));
}
