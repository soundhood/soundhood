// The results of a lookup, in groups: Sure (ticked), Please check, Different from yours. One row per song with
// its tick, what would change and why. A long group shows its first rows and a button for more, so a library
// of thousands opens at once; "Tick all" takes the whole group, shown or not.
import { useState } from "react";
import { Button, EmptyState, ErrorRow } from "../../design";
import { useApp } from "../../app/context";
import { TickRow } from "../clean/TickRow";
import { songCount } from "../library/trackInfo";
import { resultNotes, type FoundGroup, type FoundRow } from "./enrichWords";

/** Rows shown at first, and with every "Show more". */
const PAGE = 50;

function RowHelp({ row }: { row: FoundRow }) {
  return (
    <>
      {row.changes.map((c) => (
        <span className="EnrichRow-change" key={c}>
          {c}
        </span>
      ))}
      {row.why && <span className="EnrichRow-why">{row.why}</span>}
    </>
  );
}

function Group({ group }: { group: FoundGroup }) {
  const { enrich } = useApp();
  const [shown, setShown] = useState(PAGE);
  const keys = group.rows.map((r) => r.key);
  const n = keys.filter((k) => enrich.ticked.has(k)).length;
  const all = n === keys.length;
  const more = group.rows.length - shown;
  return (
    <section className="EnrichGroup" role="group" aria-label={group.title}>
      <div className="EnrichGroup-head">
        <div>
          <h3>{group.title}</h3>
          <p>{`${group.help} ${n} of ${group.rows.length} ticked.`}</p>
        </div>
        <Button small variant="text" onClick={() => enrich.tick(keys, !all)} aria-label={`${all ? "Untick" : "Tick"} all in ${group.title}`}>
          {all ? "Untick all" : "Tick all"}
        </Button>
      </div>
      {group.rows.slice(0, shown).map((r) => (
        <TickRow key={r.key} label={r.song} help={<RowHelp row={r} />} checked={enrich.ticked.has(r.key)} onChange={(on) => enrich.tick([r.key], on)} />
      ))}
      {more > 0 && (
        <div className="EnrichGroup-more">
          <Button small onClick={() => setShown((s) => s + PAGE)} aria-label={`Show more of ${group.title}`}>
            {`Show ${Math.min(more, PAGE)} more of ${songCount(group.rows.length)}`}
          </Button>
        </div>
      )}
    </section>
  );
}

export function EnrichResults() {
  const { enrich } = useApp();
  const found = enrich.found;
  if (!found) return null;
  const notes = resultNotes(found);
  const count = new Set(found.songs.map((s) => s.path)).size;
  return (
    <>
      {enrich.error && <ErrorRow title={enrich.error.title} detail={enrich.error.detail} />}
      {count === 0 ? (
        <EmptyState icon="done" title="Nothing new found" text="No certain answer for what your songs lack. A wrong year or wrong lyrics would be worse than none." />
      ) : (
        <p className="SheetNote" role="status">
          {`Found something for ${songCount(count)}. Nothing is changed yet.`}
        </p>
      )}
      {notes.map((line) => (
        <p className="SheetNote" key={line}>
          {line}
        </p>
      ))}
      {found.not_reached > 0 && (
        <div className="EnrichGroup-more">
          <Button small onClick={() => void enrich.goOn()} disabled={!enrich.mayGoOn}>
            Go on looking up
          </Button>
        </div>
      )}
      {enrich.groups.map((g) => (
        <Group key={g.id} group={g} />
      ))}
      {count > 0 && enrich.blocked && <p className="SheetNote">{enrich.blocked}</p>}
    </>
  );
}
