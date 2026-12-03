// The player's equalizer button: it opens the equalizer (a sheet), so it is no toggle; while the
// equalizer is on its icon is aqua, as Shuffle's is, and its name says so.
import { IconButton } from "./IconButton";
import { cx } from "../lib/cx";

export interface EqualizerButtonProps {
  /** The equalizer is on. */
  on: boolean;
  size: 20 | 24;
  onClick: () => void;
  className?: string;
}

export function EqualizerButton({ on, size, onClick, className }: EqualizerButtonProps) {
  return <IconButton icon="equalizer" size={size} label={on ? "Equalizer, on" : "Equalizer"} aria-haspopup="dialog" className={cx(on && "is-on", className)} onClick={onClick} />;
}
