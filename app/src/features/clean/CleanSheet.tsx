// "Clean up song files", a sheet over Settings: what it is for and Check files; the check with Stop;
// what was found, one row with a tick per kind, what always stays, the warnings and "I understand",
// which enables "Clean N files"; the run with Stop. A run ends in the report every tier-1 write ends
// in (WriteReport), with Undo this batch. Closing the sheet during a run stops it after the song it is
// at. The state lives in useClean, so a run never depends on what is on screen.
import { useId, type ReactNode } from "react";
import { Button, Checkbox, EmptyState, ErrorRow, Icon, SettingRow, Sheet } from "../../design";
import { cssVars, cx } from "../../design/lib/cx";
import { isControlTarget } from "../../design/lib/dom";
import { useApp } from "../../app/context";
import { songCount } from "../library/trackInfo";
import { ALWAYS_KEPT, fileCount, filesToClean, filesWithExtras, keptLine, kindHelp, kindTitle, leftLines, type CleanScan } from "./cleanWords";
import "../settings/settings.css";
import "./clean.css";

const TITLE = "Clean up song files";

/** A row with a tick; a tap anywhere on it changes the tick. */
function TickRow({ label, help, checked, onChange, disabled }: { label: string; help?: ReactNode; checked: boolean; onChange: (on: boolean) => void; disabled?: boolean }) {
  const id = useId();
  return (
    <div
      className={cx("SettingRow", "TickRow", !!help && "has-help", disabled ? "is-disabled" : "is-clickable")}
      onClick={(e) => {
        if (!disabled && !isControlTarget(e.target)) onChange(!checked);
      }}
    >
      <Checkbox checked={checked} onChange={onChange} disabled={disabled} aria-labelledby={`${id}-label`} aria-describedby={help ? `${id}-help` : undefined} />
      <span className="SettingRow-text">
        <span className="SettingRow-label" id={`${id}-label`}>
          {label}
        </span>
        {help && (
          <span className="SettingRow-help" id={`${id}-help`}>
            {help}
          </span>
        )}
      </span>
    </div>
  );
}

function Progress({ label, done, total }: { label: string; done: number; total: number }) {
  const part = total > 0 ? Math.min(1, done / total) : 0;
  return (
    <div className="CleanProgress">
      <p className="SheetNote" role="status">
        {label}
      </p>
      <div className="CleanProgress-bar" role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={total || 1} aria-valuenow={done}>
        <div style={cssVars({ "--progress": part })} />
      </div>
      <p className="SheetNote CleanProgress-count">{total > 0 ? `${done} of ${songCount(total)}` : "Reading the folder"}</p>
    </div>
  );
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
      <p className="SheetNote">{ALWAYS_KEPT}</p>
      <p className="SheetNote">Check files only looks. You choose what goes, and see a warning, before anything is changed.</p>
      {lib.fixtureOn && <p className="SheetNote">The test library is shown: only its files are checked and cleaned.</p>}
      {clean.error && <ErrorRow title={clean.error.title} detail={clean.error.detail} />}
      {last && (
        <SettingRow label="Last clean-up" help={`${songCount(last.count)}, ${new Date(last.ts).toLocaleDateString()}`} className="LastClean">
          <Button
            small
            icon="undo"
            onClick={() => edits.undoChanges([{ batch: last.batch, label: last.label }], "settings")}
            disabled={edits.undoBusy || clean.blocked !== ""}
          >
            {edits.undoBusy ? "Undoing" : "Undo"}
          </Button>
        </SettingRow>
      )}
    </>
  );
}

const WARNINGS = [
  "The song files are rewritten. Proton Drive will upload each of them again.",
  "Clean on one device, and let it sync, before you clean on another.",
  "Make a backup of your music folder first.",
  "Undo puts the files back exactly. A later change to a song, such as new tags, blocks Undo for that song.",
];

function ChoosePage({ scan }: { scan: CleanScan }) {
  const { clean } = useApp();
  const n = filesToClean(scan, clean.chosen);
  const kept = keptLine(scan.kept);
  const left = leftLines(scan.left);
  return (
    <>
      {clean.error && <ErrorRow title={clean.error.title} detail={clean.error.detail} />}
      <p className="SheetNote" role="status">
        {`Checked ${songCount(scan.total)}. ${fileCount(filesWithExtras(scan))} hold extra data. Untick what should stay.`}
      </p>
      <div className="CleanKinds" role="group" aria-label="What to take out">
        {scan.kinds.map((k) => (
          <TickRow key={k.kind} label={kindTitle(k.kind)} help={kindHelp(k)} checked={clean.chosen.has(k.kind)} onChange={(on) => clean.toggle(k.kind, on)} />
        ))}
      </div>
      <p className="SheetNote">{ALWAYS_KEPT}</p>
      {kept && <p className="SheetNote">{kept}</p>}
      {left.length > 0 && <p className="SheetNote">{`Left as they are. ${left.join(". ")}.`}</p>}
      <div className="CleanWarning" role="group" aria-label="Before you clean">
        <Icon name="error" size={24} />
        <div>
          <h3>Before you clean</h3>
          <ul>
            {WARNINGS.map((w) => (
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
      <EmptyState icon="done" title="Nothing to clean up" text={`Checked ${songCount(scan.total)}. None of them holds extra data.`} />
      {left.length > 0 && <p className="SheetNote">{`Not checked. ${left.join(". ")}.`}</p>}
    </>
  );
}

export function CleanSheet() {
  const { clean } = useApp();
  if (!clean.open) return null;
  const { step, scan, progress } = clean;
  const found = step === "choose" && scan ? scan : null;
  const n = found ? filesToClean(found, clean.chosen) : 0;
  const working = step === "scanning" || step === "cleaning";

  let body: ReactNode = <StartPage />;
  let footer: ReactNode = (
    <>
      <Button variant="text" onClick={clean.close}>
        Cancel
      </Button>
      <Button variant="primary" onClick={() => void clean.check()}>
        Check files
      </Button>
    </>
  );
  if (step === "scanning") {
    body = <Progress label="Checking the files. Nothing is changed." done={progress.done} total={progress.total} />;
    footer = <Button onClick={clean.stop}>{clean.stopping ? "Stopping" : "Stop"}</Button>;
  } else if (step === "cleaning") {
    body = (
      <>
        <Progress
          label={clean.stopping ? "Stopping after this song." : "Cleaning the files. Keep the app open."}
          done={progress.done}
          total={progress.total}
        />
        <p className="SheetNote">You can stop at any time: each song is either done or untouched.</p>
      </>
    );
    footer = (
      <Button onClick={clean.stop} disabled={clean.stopping}>
        {clean.stopping ? "Stopping" : "Stop"}
      </Button>
    );
  } else if (found && found.kinds.length === 0) {
    body = <NothingPage scan={found} />;
    footer = (
      <Button variant="primary" onClick={clean.close}>
        Done
      </Button>
    );
  } else if (found) {
    body = <ChoosePage scan={found} />;
    footer = (
      <>
        <Button variant="text" onClick={clean.close}>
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
