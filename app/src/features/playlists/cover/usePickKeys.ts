// The keys of a list or grid of options to pick from: one option is in the tab order, the arrows, Home and End move
// between them (Up and Down by a row, worked out from where the options are drawn), Enter or Space picks.
import { useRef, useState, type KeyboardEvent } from "react";

/** How many of `options` share the first one's line. */
function columnsOf(options: readonly HTMLElement[]): number {
  const n = options.findIndex((o) => o.offsetTop !== options[0].offsetTop);
  return n < 0 ? options.length : n;
}

/** `of`: what the list is of; another one starts at its first option. */
export function usePickKeys(count: number, onPick: (i: number) => void, of = "") {
  const box = useRef<HTMLDivElement>(null);
  const [chosen, setChosen] = useState({ of, at: 0 });
  const at = chosen.of === of ? Math.min(chosen.at, Math.max(0, count - 1)) : 0;

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const options = [...(box.current?.querySelectorAll<HTMLElement>('[role="option"]') ?? [])];
    const here = options.findIndex((o) => o === e.target);
    if (here < 0) return;
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      onPick(here);
      return;
    }
    const row = columnsOf(options);
    const by: Record<string, number> = { ArrowRight: 1, ArrowLeft: -1, ArrowDown: row, ArrowUp: -row, Home: -here, End: options.length - 1 - here };
    if (e.ctrlKey || e.altKey || e.metaKey || !(e.key in by)) return;
    e.preventDefault();
    options[here + by[e.key]]?.focus();
  };

  return {
    /** For the listbox. */
    box: { ref: box, onKeyDown },
    /** For the option `i`. */
    option: (i: number) => ({
      tabIndex: i === at ? 0 : -1,
      onFocus: () => setChosen({ of, at: i }),
      onClick: () => {
        setChosen({ of, at: i });
        onPick(i);
      },
    }),
  };
}
