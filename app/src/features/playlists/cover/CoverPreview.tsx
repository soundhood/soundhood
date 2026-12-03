// The large square of the cover sheet: what the cover would look like. The cover as it is and the default mix are a
// Mosaic, as on the playlist's card; a picture being chosen is drawn on a canvas exactly as it would be kept. One that
// is not square can be moved in it: dragged, or with the arrow keys (the square is a slider then).
import { useLayoutEffect, useRef, type KeyboardEvent, type PointerEvent } from "react";
import { cx, Mosaic } from "../../../design";
import { axisOf, dragged, keyed } from "./crop";
import { draw, type Picture } from "./picture";

export interface CoverPreviewProps {
  /** What it shows, in words. */
  label: string;
  covers: readonly string[];
  picture: Picture | null;
  pos: number;
  onMove: (pos: number) => void;
  /** It cannot be moved now: it is being saved. */
  held?: boolean;
  className?: string;
}

/** Where the picture is, in words: how far it is moved to the end the arrow keys move it to. */
function placeOf(axis: "x" | "y", pos: number): string {
  const n = Math.round((1 - pos) * 100);
  return axis === "x" ? `${n} % to the right` : `${n} % down`;
}

export function CoverPreview({ label, covers, picture, pos, onMove, held, className }: CoverPreviewProps) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const drag = useRef<{ id: number; x: number; y: number; pos: number } | null>(null);

  useLayoutEffect(() => {
    if (canvas.current && picture) draw(canvas.current, picture, pos);
  }, [picture, pos]);

  if (!picture) {
    return (
      <div className={cx("CoverPreview", className)} role="img" aria-label={label}>
        <Mosaic covers={covers} />
      </div>
    );
  }

  const art = <canvas ref={canvas} />;
  const axis = axisOf(picture);
  if (!axis) {
    return (
      <div className={cx("CoverPreview", className)} role="img" aria-label={label}>
        {art}
      </div>
    );
  }

  const onPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || held) return;
    drag.current = { id: e.pointerId, x: e.clientX, y: e.clientY, pos };
    e.currentTarget.setPointerCapture?.(e.pointerId);
  };
  const onPointerMove = (e: PointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (!d || d.id !== e.pointerId || held) return;
    onMove(dragged(picture, d.pos, e.clientX - d.x, e.clientY - d.y, e.currentTarget.clientWidth));
  };
  const end = () => {
    drag.current = null;
  };
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.ctrlKey || e.altKey || e.metaKey || held) return;
    const to = keyed(picture, pos, e.key);
    if (to === null) return;
    e.preventDefault();
    onMove(to);
  };

  return (
    <div
      className={cx("CoverPreview", "is-movable", axis === "x" ? "is-wide" : "is-tall", className)}
      role="slider"
      tabIndex={0}
      aria-label={`${label}. Move the picture`}
      aria-disabled={held || undefined}
      aria-orientation={axis === "x" ? "horizontal" : "vertical"}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round((1 - pos) * 100)}
      aria-valuetext={placeOf(axis, pos)}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={end}
      onPointerCancel={end}
      onKeyDown={onKeyDown}
    >
      {art}
    </div>
  );
}
