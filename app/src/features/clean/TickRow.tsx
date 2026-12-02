// A settings row with a tick in front; a tap anywhere on it changes the tick. The sheets of the tools use it
// (Clean up song files, Enrich songs).
import { useId, type ReactNode } from "react";
import { Checkbox } from "../../design";
import { cx } from "../../design/lib/cx";
import { isControlTarget } from "../../design/lib/dom";
import "./clean.css";

export interface TickRowProps {
  label: ReactNode;
  help?: ReactNode;
  checked: boolean;
  onChange: (on: boolean) => void;
  disabled?: boolean;
}

export function TickRow({ label, help, checked, onChange, disabled }: TickRowProps) {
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
