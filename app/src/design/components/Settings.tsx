// Settings rows, the parts of the SettingsSheet (one component on every device: the phone's sheet
// and the desktop's Ctrl+comma dialog). A group is a heading (with an icon) over a card of rows; a row is a label
// with an optional help line and one control on the right: a Switch (SwitchRow, the whole row is the
// click target), a Dropdown, a small Button, or a value with a chevron that opens a sub-sheet
// (ValueRow). A row can be both (SwitchValueRow): its text opens the sub-sheet, the Switch on the right, behind
// a line, turns the thing on and off. A stacked row puts the control under the label (a field with a Paste button).
import { useId, type ReactNode } from "react";
import { cx } from "../lib/cx";
import { isControlTarget } from "../lib/dom";
import type { IconName } from "../icons/icons";
import { Icon } from "./Icon";
import { Switch } from "./Switch";

export interface SettingGroupProps {
  title: string;
  icon?: IconName;
  children: ReactNode;
  className?: string;
}

export function SettingGroup({ title, icon, children, className }: SettingGroupProps) {
  const id = useId();
  return (
    <section className={cx("SettingGroup", className)} aria-labelledby={id}>
      <h3 id={id}>
        {icon && <Icon name={icon} size={20} />}
        {title}
      </h3>
      <div className="SettingGroup-card">{children}</div>
    </section>
  );
}

export interface SettingRowProps {
  label: ReactNode;
  help?: ReactNode;
  /** The one control. */
  children?: ReactNode;
  /** The control under the label instead of beside it. */
  stacked?: boolean;
  /** Id for the label, so the control can point at it with aria-labelledby. */
  labelId?: string;
  className?: string;
}

export function SettingRow({ label, help, children, stacked, labelId, className }: SettingRowProps) {
  return (
    <div className={cx("SettingRow", stacked && "is-stacked", className)}>
      <div className="SettingRow-text">
        <div className="SettingRow-label" id={labelId}>
          {label}
        </div>
        {help && <div className="SettingRow-help">{help}</div>}
      </div>
      {children}
    </div>
  );
}

export interface SwitchRowProps {
  label: string;
  help?: ReactNode;
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
}

/** A setting with a Switch; a tap anywhere on the row toggles it. */
export function SwitchRow({ label, help, checked, onChange, disabled }: SwitchRowProps) {
  const id = useId();
  return (
    <div
      className={cx("SettingRow", "is-clickable", disabled && "is-disabled")}
      onClick={(e) => {
        if (!disabled && !isControlTarget(e.target)) onChange(!checked);
      }}
    >
      <div className="SettingRow-text">
        <div className="SettingRow-label" id={`${id}-label`}>
          {label}
        </div>
        {help && (
          <div className="SettingRow-help" id={`${id}-help`}>
            {help}
          </div>
        )}
      </div>
      <Switch
        checked={checked}
        onChange={onChange}
        disabled={disabled}
        aria-labelledby={`${id}-label`}
        aria-describedby={help ? `${id}-help` : undefined}
      />
    </div>
  );
}

export interface SwitchValueRowProps {
  label: string;
  help: ReactNode;
  checked: boolean;
  onChange: (checked: boolean) => void;
  onOpen: () => void;
}

/** A setting with a sub-sheet and a Switch of its own: the text opens the sheet, the Switch switches. */
export function SwitchValueRow({ label, help, checked, onChange, onOpen }: SwitchValueRowProps) {
  return (
    <div className="SettingRow is-split">
      <button type="button" className="SettingRow-open" aria-haspopup="dialog" onClick={onOpen}>
        <span className="SettingRow-text">
          <span className="SettingRow-label">{label}</span>
          <span className="SettingRow-help">{help}</span>
        </span>
        <Icon name="chevronRight" size={20} />
      </button>
      {/* The whole end of the row turns it, as a switch row does. */}
      <div className="SettingRow-switch" onClick={(e) => !isControlTarget(e.target) && onChange(!checked)}>
        <Switch checked={checked} onChange={onChange} aria-label={label} />
      </div>
    </div>
  );
}

export interface ValueRowProps {
  label: string;
  help?: ReactNode;
  value: ReactNode;
  onClick: () => void;
}

/** A value with a chevron; the row is one button that opens a sub-sheet. */
export function ValueRow({ label, help, value, onClick }: ValueRowProps) {
  return (
    <button type="button" className="SettingRow is-clickable" onClick={onClick}>
      <span className="SettingRow-text">
        <span className="SettingRow-label">{label}</span>
        {help && <span className="SettingRow-help">{help}</span>}
      </span>
      <span className="SettingRow-value">
        {value}
        <Icon name="chevronRight" size={20} />
      </span>
    </button>
  );
}
