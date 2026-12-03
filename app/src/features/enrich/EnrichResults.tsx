// The results of a lookup, in groups: Sure (ticked), Please check, Different from yours. One row per song with
// its tick, what would change and why (TickGroup).
import { Button, EmptyState, ErrorRow } from "../../design";
import { useApp } from "../../app/context";
import { TickGroup } from "../clean/TickGroup";
import { TickRow } from "../clean/TickRow";
import { songCount } from "../library/trackInfo";
import { resultNotes, type FoundGroup, type FoundRow } from "./enrichWords";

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
  const keys = group.rows.map((r) => r.key);
  return (
    <TickGroup
      title={group.title}
      help={group.help}
      items={group.rows}
      ticked={keys.filter((k) => enrich.ticked.has(k)).length}
      onAll={(on) => enrich.tick(keys, on)}
      row={(r) => <TickRow key={r.key} label={r.song} help={<RowHelp row={r} />} checked={enrich.ticked.has(r.key)} onChange={(on) => enrich.tick([r.key], on)} />}
    />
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
        <EmptyState icon="done" title="Nothing new found" text="No certain answer for what your songs lack. A wrong answer would be worse than none." />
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
        <div className="TickGroup-more">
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
