// "Check Proton Drive" in Settings: the button, how far a running check is with Cancel, and the last result.
import { useEffect, useState } from "react";
import { Button, SettingRow } from "../../design";
import { useApp } from "../../app/context";
import { CHECK_OFF_LINE } from "../../testLibrary";
import { CHECK_HELP, stageNumbers, stageText } from "./checkWords";
import { useCheckProgress } from "./useProtonCheck";

function Progress() {
  const p = useCheckProgress();
  const [time, setTime] = useState(() => Date.now());
  // The list comes all at once, so only the clock shows that it is going.
  useEffect(() => {
    const t = setInterval(() => setTime(Date.now()), 1000);
    return () => clearInterval(t);
  }, []);
  return (
    <span className="CheckProgress">
      <span role="status">{stageText(p)}</span>
      {stageNumbers(p, Math.max(0, time - p.since))}
    </span>
  );
}

export function CheckRows() {
  const { proton: p, dl, edits, lib } = useApp();
  const check = p.check;
  const off = p.protonBusy !== "" || dl.dlBusy || edits.undoBusy || lib.fixtureOn;
  return (
    <>
      <SettingRow label="Check Proton Drive" help={check.running ? <Progress /> : lib.fixtureOn ? CHECK_OFF_LINE : CHECK_HELP}>
        {check.running ? (
          <Button small onClick={check.stop} disabled={check.stopping}>
            {check.stopping ? "Stopping" : "Cancel"}
          </Button>
        ) : (
          <Button small aria-label="Check Proton Drive" onClick={check.start} disabled={off}>
            Check
          </Button>
        )}
      </SettingRow>
      {check.result && !check.running && (
        <SettingRow label="Last check" help={new Date(check.result.at).toLocaleString()}>
          <Button small onClick={check.show}>
            Show
          </Button>
        </SettingRow>
      )}
    </>
  );
}
