// Settings, Song tools: the row that opens "Enrich songs". While a lookup runs it says how far it is.
import { Button, SettingRow } from "../../design";
import { useApp } from "../../app/context";
import { songCount } from "../library/trackInfo";
import { useLookupProgress } from "./enrichProgress";

export function EnrichRow() {
  const { enrich } = useApp();
  const p = useLookupProgress();
  const help = enrich.running
    ? p.asking
      ? `Looking up: ${p.done} of ${songCount(p.total)}`
      : "Looking up"
    : "Finds the right title and artist, and the release year, album, genre and lyrics songs lack. Shows what it found before it changes anything.";
  return (
    <SettingRow label="Enrich songs" help={help}>
      <Button small onClick={enrich.openSheet}>
        Open
      </Button>
    </SettingRow>
  );
}
