// What "Check Proton Drive" found, a sheet over Settings: what it means, the numbers, the groups worth a look
// with a few names each, and Copy result.
import { Button, SettingGroup, SettingRow, Sheet } from "../../design";
import { useApp } from "../../app/context";
import { meaning, nameLine, notes, problems, resultText, sections } from "./checkWords";
import "../settings/settings.css";
import "./sync.css";

export function CheckSheet() {
  const { proton, log } = useApp();
  const { result, hide } = proton.check;
  if (!result) return null;
  const { outcome, at } = result;
  const found = problems(outcome);
  const copy = () => void log.copyText(resultText(outcome, new Date(at).toLocaleString()), "Result copied", "the result");
  return (
    <Sheet
      open
      onClose={hide}
      title="Check Proton Drive"
      tall
      className="CheckSheet"
      footer={
        <>
          <Button icon="copy" onClick={copy}>
            Copy result
          </Button>
          <Button variant="primary" onClick={hide}>
            Done
          </Button>
        </>
      }
    >
      <p className="CheckMeaning">{meaning(outcome)}</p>
      {notes(outcome).map((n) => (
        <p key={n} className="SheetNote">
          {n}
        </p>
      ))}
      {sections(outcome).map((s) => (
        <SettingGroup key={s.title} title={s.title}>
          {s.rows.map(([label, value]) => (
            <SettingRow key={label} label={label} className="CheckNumber">
              <span>{value}</span>
            </SettingRow>
          ))}
        </SettingGroup>
      ))}
      {found.length > 0 && (
        <SettingGroup title="A closer look">
          {found.map((p) => (
            <SettingRow key={p.title} label={`${p.title}: ${p.count}`} help={nameLine(p)} className="CheckNames" />
          ))}
        </SettingGroup>
      )}
    </Sheet>
  );
}
