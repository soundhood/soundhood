// "Clean up song files", a sheet over Settings: what it is for and Check files; the check with Stop;
// what was found, the titles and artists that came from a video (CleanTitles) and one row with a tick per kind, what
// never goes, the warnings and "I understand", which enables "Clean N files"; the run with Stop. A run ends in the report every tier-1 write ends
// in (WriteReport), with Undo this batch. Closing the sheet during a run stops it after the song it is
// at. Ticks set by hand outlive an Esc or a tap beside the sheet. The state lives in useClean, so a run never depends on
// what is on screen.
import { Fragment, type ReactNode } from "react";
import { Button, EmptyState, ErrorRow, Icon, SettingRow, Sheet } from "../../design";
import { useApp } from "../../app/context";
import { songCount } from "../library/trackInfo";
import { useCleanProgress } from "./cleanProgress";
import { fileCount, filesToClean, foundLine, keptLine, keywordTexts, kindHelp, kindTitle, leftLines, NEVER_TAKEN, warnings, type CleanScan, type KindCount } from "./cleanWords";
import { CleanTitles } from "./CleanTitles";
import { ProgressBlock } from "./ProgressBlock";
import { TickRow } from "./TickRow";
import { UndoingLabel } from "./UndoingLabel";
import "../settings/settings.css";
import "./clean.css";

const TITLE = "Clean up song files";

function Progress({ label }: { label: string }) {
  const { done, total } = useCleanProgress();
  return <ProgressBlock label={label} done={done} total={total} line={total > 0 ? `${done} of ${songCount(total)}` : "Reading the folder"} />;
}

function StartPage() {
  const { lib, clean, edits } = useApp();
  const last = clean.last;
  return (
    <>
      <p className="SheetNote">
        Songs you download can carry extra data inside the file: the link they came from, a long description, the name of the program that made them. This
        takes it out. The song plays and sounds the same.
      </p>
      <p className="SheetNote">
        It also finds songs that still have the title of their video, such as &quot;Artist - Song (Official Video)&quot;, and offers the real title and artist.
        File names stay as they are.
      </p>
      <p className="SheetNote">{NEVER_TAKEN}</p>
      <p className="SheetNote">Check files only looks. You choose what changes, and see a warning, before anything is changed.</p>
      {lib.fixtureOn && <p className="SheetNote">The test library is shown: only its files are checked and cleaned.</p>}
      {clean.error && <ErrorRow title={clean.error.title} detail={clean.error.detail} />}
      {last && (
        <SettingRow
          label="Last clean-up"
          help={`${songCount(last.count)}, ${new Date(last.ts).toLocaleDateString()}${last.other_device ? ", made on another device or before a reinstall" : ""}`}
          className="LastClean"
        >
          <Button
            small
            icon="undo"
            onClick={() => edits.undoChanges([{ batch: last.batch, label: last.label }], "settings")}
            disabled={edits.undoBusy || clean.blocked !== ""}
          >
            {edits.undoBusy ? <UndoingLabel /> : "Undo"}
          </Button>
        </SettingRow>
      )}
    </>
  );
}

/** Under the keyword lists' tick: the text of each, whole, with its song. */
function KeywordTexts({ kind }: { kind: KindCount }) {
  const texts = keywordTexts(kind);
  if (!texts.length) return null;
  return (
    <ul className="CleanTexts" aria-label="Keyword lists that would go">
      {texts.map((t) => (
        <li key={`${t.song} ${t.text}`}>
          <span className="CleanTexts-song">{t.song}</span>
          <span>{t.text}</span>
        </li>
      ))}
    </ul>
  );
}

function ChoosePage({ scan }: { scan: CleanScan }) {
  const { clean, isMobile } = useApp();
  const n = filesToClean(scan, clean.chosen, clean.ticked);
  const extras = scan.kinds.length > 0;
  const kept = keptLine(scan.kept);
  const left = leftLines(scan.left);
  return (
    <>
      {clean.error && <ErrorRow title={clean.error.title} detail={clean.error.detail} />}
      <p className="SheetNote" role="status">
        {foundLine(scan)}
      </p>
      {scan.titles.length > 0 && <CleanTitles scan={scan} alone={!extras} />}
      {extras && (
        <>
          <div className="CleanKinds" role="group" aria-label="What to take out">
            {scan.kinds.map((k) => (
              <Fragment key={k.kind}>
                <TickRow label={kindTitle(k.kind)} help={kindHelp(k)} checked={clean.chosen.has(k.kind)} onChange={(on) => clean.toggle(k.kind, on)} />
                <KeywordTexts kind={k} />
              </Fragment>
            ))}
          </div>
          <p className="SheetNote">{NEVER_TAKEN}</p>
        </>
      )}
      {kept && <p className="SheetNote">{kept}</p>}
      {left.length > 0 && <p className="SheetNote">{`Left as they are. ${left.join(". ")}.`}</p>}
      <div className="CleanWarning" role="group" aria-label="Before you clean">
        <Icon name="error" size={24} />
        <div>
          <h3>Before you clean</h3>
          <ul>
            {warnings(isMobile).map((w) => (
              <li key={w}>{w}</li>
            ))}
          </ul>
        </div>
      </div>
      <TickRow label="I understand these files will be rewritten" checked={clean.agreed && n > 0} onChange={clean.setAgreed} disabled={n === 0} />
      {clean.blocked && <p className="SheetNote">{clean.blocked}</p>}
    </>
  );
}

function NothingPage({ scan }: { scan: CleanScan }) {
  const left = leftLines(scan.left);
  return (
    <>
      <EmptyState icon="done" title="Nothing to clean up" text={`Checked ${songCount(scan.total)}. None of them holds extra data or the title of a video.`} />
      {left.length > 0 && <p className="SheetNote">{`Not checked. ${left.join(". ")}.`}</p>}
    </>
  );
}

export function CleanSheet() {
  const { clean, edits } = useApp();
  if (!clean.open) return null;
  const { step, scan } = clean;
  const found = step === "choose" && scan ? scan : null;
  const n = found ? filesToClean(found, clean.chosen, clean.ticked) : 0;
  const working = step === "scanning" || step === "cleaning";

  let body: ReactNode = <StartPage />;
  let footer: ReactNode = (
    <>
      <Button variant="text" onClick={clean.cancel}>
        Cancel
      </Button>
      <Button variant="primary" onClick={() => void clean.check()} disabled={edits.undoBusy}>
        Check files
      </Button>
    </>
  );
  if (step === "scanning") {
    body = <Progress label="Checking the files. Nothing is changed." />;
    footer = <Button onClick={clean.stop}>{clean.stopping ? "Stopping" : "Stop"}</Button>;
  } else if (step === "cleaning") {
    body = (
      <>
        <Progress label={clean.stopping ? "Stopping after this song." : "Cleaning the files. Keep the app open."} />
        <p className="SheetNote">You can stop at any time: each song is either done or untouched.</p>
      </>
    );
    footer = (
      <Button onClick={clean.stop} disabled={clean.stopping}>
        {clean.stopping ? "Stopping" : "Stop"}
      </Button>
    );
  } else if (found && found.kinds.length === 0 && found.titles.length === 0) {
    body = <NothingPage scan={found} />;
    footer = (
      <Button variant="primary" onClick={clean.cancel}>
        Done
      </Button>
    );
  } else if (found) {
    body = <ChoosePage scan={found} />;
    footer = (
      <>
        <Button variant="text" onClick={clean.cancel}>
          Cancel
        </Button>
        <Button variant="danger" onClick={() => void clean.run()} disabled={n === 0 || !clean.agreed || clean.blocked !== ""}>
          {`Clean ${fileCount(n)}`}
        </Button>
      </>
    );
  }
  return (
    <Sheet open onClose={clean.close} title={TITLE} tall dismissible={!working} closeLabel={working ? "Stop" : "Close"} className="CleanSheet" footer={footer}>
      {body}
    </Sheet>
  );
}
