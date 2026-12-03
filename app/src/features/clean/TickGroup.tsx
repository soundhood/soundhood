// A group of rows with a tick each: what it is, how many are ticked, and one button that ticks or unticks all of
// them, shown or not (Clean up song files, Enrich songs). A long group shows its first rows and a button for more, so
// a library of thousands opens at once; each press shows as many again, with the focus on the first new row.
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { Button } from "../../design";
import { songCount } from "../library/trackInfo";
import "./clean.css";

/** Rows shown at first. */
const PAGE = 50;

export interface TickGroupProps<T> {
  title: string;
  help: string;
  items: readonly T[];
  /** How many of them are ticked. */
  ticked: number;
  onAll: (on: boolean) => void;
  /** One row, with its key. */
  row: (item: T) => ReactNode;
}

export function TickGroup<T>({ title, help, items, ticked, onAll, row }: TickGroupProps<T>) {
  const [shown, setShown] = useState(PAGE);
  const rows = useRef<HTMLDivElement>(null);
  const first = useRef(-1);
  const all = ticked === items.length;
  const more = items.length - shown;
  useLayoutEffect(() => {
    if (first.current < 0) return;
    const at = rows.current?.querySelectorAll<HTMLElement>(".Checkbox")[first.current];
    first.current = -1;
    at?.focus({ preventScroll: true });
  }, [shown]);
  return (
    <section className="TickGroup" role="group" aria-label={title}>
      <div className="TickGroup-head">
        <div>
          <h3>{title}</h3>
          <p>{`${help} ${ticked} of ${items.length} ticked.`}</p>
        </div>
        <Button small variant="text" onClick={() => onAll(!all)} aria-label={`${all ? "Untick" : "Tick"} all in ${title}`}>
          {all ? "Untick all" : "Tick all"}
        </Button>
      </div>
      <div ref={rows}>{items.slice(0, shown).map(row)}</div>
      {more > 0 && (
        <div className="TickGroup-more">
          <Button
            small
            onClick={() => {
              first.current = shown;
              setShown(shown * 2);
            }}
            aria-label={`Show more of ${title}`}
          >
            {`Show ${Math.min(more, shown)} more of ${songCount(items.length)}`}
          </Button>
        </div>
      )}
    </section>
  );
}
