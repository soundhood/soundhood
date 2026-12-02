// How far a tool's work is: what it does in words, a bar, and a line with the numbers (Clean up song files,
// Enrich songs).
import type { ReactNode } from "react";
import { cssVars } from "../../design/lib/cx";
import "./clean.css";

export interface ProgressBlockProps {
  label: string;
  done: number;
  /** 0: not known yet. */
  total: number;
  line: ReactNode;
}

export function ProgressBlock({ label, done, total, line }: ProgressBlockProps) {
  const part = total > 0 ? Math.min(1, done / total) : 0;
  return (
    <div className="CleanProgress">
      <p className="SheetNote" role="status">
        {label}
      </p>
      <div className="CleanProgress-bar" role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={total || 1} aria-valuenow={done}>
        <div style={cssVars({ "--progress": part })} />
      </div>
      <p className="SheetNote CleanProgress-count">{line}</p>
    </div>
  );
}
