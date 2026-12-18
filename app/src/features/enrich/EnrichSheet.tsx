// "Enrich songs", a sheet over Settings, the same on the phone and the PC: what to look up (with how many
// songs lack it and how long that takes), the lookup with Stop, its results (EnrichResults), the writes with
// Stop. The first page has the Online lookups switch, on or off, always in its place. Closing the sheet leaves a lookup running. The state
// lives in useEnrich, so nothing depends on what is on screen.
import type { ReactNode } from "react";
import { Button, ErrorRow, SettingRow, Sheet, SwitchRow } from "../../design";
import { useApp } from "../../app/context";
import { ProgressBlock } from "../clean/ProgressBlock";
import { TickRow } from "../clean/TickRow";
import { UndoingLabel } from "../clean/UndoingLabel";
import { songCount } from "../library/trackInfo";
import { lookProgress, useLookupProgress, useStepProgress, writeProgress } from "./enrichProgress";
import { asking, countsLine, estimate, lackCounts, WHAT_IS_SENT } from "./enrichWords";
import { EnrichResults } from "./EnrichResults";
import "../settings/settings.css";
import "./enrich.css";

const TITLE = "Enrich songs";

function Counting() {
  const { done, total } = useStepProgress(lookProgress);
  return (
    <p className="SheetNote" role="status">
      {total > 0 ? `Counting what is missing: ${done} of ${songCount(total)}` : "Counting what is missing"}
    </p>
  );
}

/** The same switch as in Settings. It stays where it is when pressed, so it can be pressed back. */
function LookupsSwitch() {
  const { prefs } = useApp();
  return (
    <>
      <SwitchRow label="Online lookups" help={WHAT_IS_SENT} checked={prefs.lookups} onChange={prefs.setLookups} />
      <p className="SheetNote" role="status">
        {prefs.lookups
          ? "Online lookups are on. You can turn them off here or in Settings."
          : "Online lookups are off, so nothing can be looked up. Turn them on here or in Settings."}
      </p>
    </>
  );
}

function StartPage() {
  const { enrich, lib, prefs, edits } = useApp();
  const { look, choice, last } = enrich;
  const lack = look ? lackCounts(look.lacking) : null;
  const on = { on: prefs.lookups, musicbrainz: prefs.musicbrainz, lrclib: prefs.lrclib, new_downloads: prefs.newDownloads };
  const ask = look ? asking(look.lacking, choice, on) : null;
  const maybeWrong = lack ? (lack.names ? ` ${songCount(lack.names)} may have the wrong artist.` : " No song seems to need it.") : "";
  const missing = (n: number | undefined, what: string) => (n === undefined ? "" : n === 0 ? ` Every song has ${what}.` : ` ${songCount(n)} ${n === 1 ? "has" : "have"} none.`);
  // Songs whose text must stay are under "No genre yet" in the lists too.
  const held = look?.genre_texts_held ?? 0;
  const genresMissing = () =>
    (held && !lack?.genres ? "" : missing(lack?.genres, "a genre")) + (held ? ` In ${songCount(held)} a text that is no genre stays, because the app could not put it back exactly.` : "");
  const off = (service: string) => ` ${service} is off in Settings.`;
  return (
    <>
      <p className="SheetNote">Looks up what your songs lack, and artists that may be wrong, and shows you what it found. Nothing is changed until you say so.</p>
      {enrich.error && <ErrorRow title={enrich.error.title} detail={enrich.error.detail} />}
      {lib.fixtureOn ? (
        <p className="SheetNote" role="status">
          The test library is shown. Its songs are made up, so nothing is looked up for them.
        </p>
      ) : (
        <LookupsSwitch />
      )}
      <div className="EnrichChoice" role="group" aria-label="What to look up">
        <TickRow
          label="Titles and artists"
          help={`For songs from a video that have its title, and its channel as the artist. From MusicBrainz.${prefs.musicbrainz ? maybeWrong : off("MusicBrainz")}`}
          checked={choice.names && prefs.musicbrainz}
          onChange={(v) => enrich.choose("names", v)}
          disabled={!prefs.musicbrainz}
        />
        <TickRow
          label="Release year"
          help={`The year a song first came out, from MusicBrainz.${prefs.musicbrainz ? missing(lack?.years, "a year") : off("MusicBrainz")}`}
          checked={choice.years && prefs.musicbrainz}
          onChange={(v) => enrich.choose("years", v)}
          disabled={!prefs.musicbrainz}
        />
        <TickRow
          label="Also show years that differ from mine"
          help="Asks about songs that have a year too. You see both years and choose."
          checked={choice.recheck && choice.years && prefs.musicbrainz}
          onChange={(v) => enrich.choose("recheck", v)}
          disabled={!choice.years || !prefs.musicbrainz}
        />
        <TickRow
          label="Album"
          help={`The first album with the song, from MusicBrainz.${prefs.musicbrainz ? missing(lack?.albums, "an album") : off("MusicBrainz")}`}
          checked={choice.albums && prefs.musicbrainz}
          onChange={(v) => enrich.choose("albums", v)}
          disabled={!prefs.musicbrainz}
        />
        <TickRow
          label="Genre"
          help={`One genre per song, such as Rock or Jazz, from MusicBrainz.${prefs.musicbrainz ? genresMissing() : off("MusicBrainz")}`}
          checked={choice.genres && prefs.musicbrainz}
          onChange={(v) => enrich.choose("genres", v)}
          disabled={!prefs.musicbrainz}
        />
        <TickRow
          label="Lyrics"
          help={`From LRCLIB, as a small text file beside the song. A lyrics file you have is never replaced.${prefs.lrclib ? missing(lack?.lyrics, "lyrics") : off("LRCLIB")}`}
          checked={choice.lyrics && prefs.lrclib}
          onChange={(v) => enrich.choose("lyrics", v)}
          disabled={!prefs.lrclib}
        />
      </div>
      {!look && !enrich.error && <Counting />}
      {look && ask && (
        <p className="SheetNote" role="status">
          {ask.songs === 0
            ? "Nothing to look up with these ticks."
            : `${estimate(ask)}, at the pace the services allow. You can stop at any time and go on later: what was found is kept.`}
        </p>
      )}
      <p className="SheetNote">
        A year of 1900 or older, or one that has not come yet, cannot be right: it counts as missing, and a found year takes its place. The year of a download is often the year it was put online: it is
        looked up too, and you choose. A genre that is only a video's category, such as Music, or a list of its keywords counts as missing too, even when the list names a genre. A text that is no
        genre, such as "dj set", is looked up as well, and you choose. A real genre always stays as it is.
      </p>
      {look?.left.map((l) => (
        <p className="SheetNote" key={l.name}>{`${l.files} ${l.files === 1 ? "file" : "files"} not looked at: ${l.name}.`}</p>
      ))}
      {last && (
        <SettingRow label="Last time" help={`${songCount(last.count)}, ${new Date(last.ts).toLocaleDateString()}`} className="LastEnrich">
          <Button small icon="undo" onClick={() => edits.undoChanges([{ batch: last.batch, label: last.label }], "settings")} disabled={edits.undoBusy || enrich.blocked !== ""}>
            {edits.undoBusy ? <UndoingLabel /> : "Undo"}
          </Button>
        </SettingRow>
      )}
    </>
  );
}

function AskingPage() {
  const { enrich, isMobile } = useApp();
  const p = useLookupProgress();
  const found = countsLine(p);
  const line = !p.asking ? (p.total > 0 ? `${p.done} of ${songCount(p.total)} read` : "Reading the folder") : `${p.done} of ${songCount(p.total)} to look up. Found so far: ${found || "nothing yet"}`;
  return (
    <>
      <ProgressBlock
        label={enrich.stopping ? "Stopping." : p.asking ? "Looking up. Nothing is changed." : "Reading what the songs lack. Nothing is changed."}
        done={p.done}
        total={p.total}
        line={line}
      />
      <p className="SheetNote">You can close this: the lookup goes on and a message says when it is done.</p>
      {isMobile && <p className="SheetNote">Keep the app open. If Android pauses it, start again later: what was found is kept.</p>}
    </>
  );
}

function WritingPage() {
  const { enrich } = useApp();
  const { done, total } = useStepProgress(writeProgress);
  return (
    <>
      <ProgressBlock
        label={enrich.stopping ? "Stopping after this song." : "Writing into the songs. Keep the app open."}
        done={done}
        total={total}
        line={total > 0 ? `${done} of ${songCount(total)}` : "Getting ready"}
      />
      <p className="SheetNote">You can stop at any time: each song is either done or untouched.</p>
    </>
  );
}

export function EnrichSheet() {
  const { enrich, prefs, lib } = useApp();
  if (!enrich.open) return null;
  const { step, found, look, choice } = enrich;
  const on = { on: prefs.lookups, musicbrainz: prefs.musicbrainz, lrclib: prefs.lrclib, new_downloads: prefs.newDownloads };
  const ask = look ? asking(look.lacking, choice, on) : null;
  const ready = prefs.lookups && !lib.fixtureOn && !!ask && ask.songs > 0;
  const n = enrich.chosenSongs;

  let body: ReactNode = <StartPage />;
  let footer: ReactNode = (
    <>
      <Button variant="text" onClick={enrich.close}>
        Cancel
      </Button>
      <Button variant="primary" onClick={() => void enrich.start()} disabled={!ready}>
        Start
      </Button>
    </>
  );
  if (step === "asking") {
    body = <AskingPage />;
    footer = (
      <>
        <Button variant="text" onClick={enrich.close}>
          Close
        </Button>
        <Button onClick={enrich.stop} disabled={enrich.stopping}>
          {enrich.stopping ? "Stopping" : "Stop"}
        </Button>
      </>
    );
  } else if (step === "writing") {
    body = <WritingPage />;
    footer = (
      <Button onClick={enrich.stop} disabled={enrich.stopping}>
        {enrich.stopping ? "Stopping" : "Stop"}
      </Button>
    );
  } else if (step === "found" && found) {
    body = <EnrichResults />;
    footer = found.songs.length ? (
      <>
        <Button variant="text" onClick={() => void enrich.discard()}>
          Discard results
        </Button>
        <Button variant="primary" onClick={() => void enrich.apply()} disabled={n === 0 || enrich.blocked !== ""}>
          {`Enrich ${songCount(n)}`}
        </Button>
      </>
    ) : (
      <>
        <Button variant="text" onClick={() => void enrich.discard()}>
          Look up again
        </Button>
        <Button variant="primary" onClick={enrich.close}>
          Done
        </Button>
      </>
    );
  }
  const writing = step === "writing";
  return (
    <Sheet open onClose={enrich.close} title={TITLE} tall dismissible={!writing} closeLabel={writing ? "Stop" : "Close"} className="EnrichSheet" footer={footer}>
      {body}
    </Sheet>
  );
}
