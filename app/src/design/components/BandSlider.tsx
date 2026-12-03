// BandSlider: one of the equalizer's upright sliders (bands.css): its value over it, its name under
// it, a line at zero, the filled part from zero to the knob. Whole steps only.
// Pointer: the whole column is the target (never a neighbour: the pointer is captured). The mouse
// goes to where it is pressed, or takes the knob as it is; a finger moves the knob by as far as it
// moves, from wherever it touched, and a tap goes there. Nothing scrolls meanwhile (touch-action).
// A double press goes to zero, unless its second half is a drag. The wheel acts only on the slider that has the focus.
// Keys: the arrows one step, Page Up and Down three, Home and End the ends, 0 zero; with Ctrl, Alt
// or Meta held the arrows are left to the app's own shortcuts, as in Slider.
import { useEffect, useEffectEvent, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { clamp, cssVars, cx } from "../lib/cx";

export interface BandSliderProps {
  value: number;
  min: number;
  max: number;
  /** Under the slider ("62"). */
  name: string;
  /** Over the slider ("+4"). */
  shown: string;
  /** Read out as its name ("62 hertz"). */
  label: string;
  /** Read out as its value ("plus 4 decibels"). */
  valueText: string;
  onChange: (value: number) => void;
  disabled?: boolean;
}

/** The knob's middle stays this far from the slider's ends (bands.css has the same). */
const INSET = 10;
/** A finger that moved less than this was a tap. */
const SLOP = 4;
const PAGE = 3;
/** This much wheel is one step: a notch of a mouse wheel is more, a touchpad sends many small ones. */
const WHEEL = 40;

type Drag = { id: number; y: number; from: number; moved: boolean };

export function BandSlider({ value, min, max, name, shown, label, valueText, onChange, disabled }: BandSliderProps) {
  const track = useRef<HTMLDivElement>(null);
  const drag = useRef<Drag | null>(null);
  /** The last press was dragged along. */
  const pulled = useRef(false);
  const [dragging, setDragging] = useState(false);
  const part = (clamp(value, min, max) - min) / (max - min);

  const go = (v: number) => {
    const next = Math.round(clamp(v, min, max)) + 0;
    if (!disabled && next !== value) onChange(next);
  };

  /** Decibels (or whatever the steps are) per pixel, and the value at a height on the screen. */
  const perPx = () => (max - min) / Math.max(1, (track.current?.clientHeight ?? 0) - 2 * INSET);
  const at = (y: number) => max - (y - (track.current?.getBoundingClientRect().top ?? 0) - INSET) * perPx();

  const onPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if (disabled || !e.isPrimary || e.button !== 0) return;
    const touch = e.pointerType === "touch";
    const onKnob = Math.abs(at(e.clientY) - value) <= INSET * perPx();
    e.currentTarget.setPointerCapture(e.pointerId);
    e.currentTarget.focus({ preventScroll: true });
    drag.current = { id: e.pointerId, y: e.clientY, from: touch || onKnob ? value : at(e.clientY), moved: !touch };
    if (!touch && !onKnob) go(at(e.clientY));
    pulled.current = false;
    setDragging(true);
  };
  const onPointerMove = (e: PointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (!d || d.id !== e.pointerId) return;
    if (Math.abs(e.clientY - d.y) >= SLOP) pulled.current = true;
    if (!d.moved && !pulled.current) return;
    d.moved = true;
    go(d.from + (d.y - e.clientY) * perPx());
  };
  const end = (e: PointerEvent<HTMLDivElement>, up: boolean) => {
    const d = drag.current;
    if (!d || d.id !== e.pointerId) return;
    drag.current = null;
    setDragging(false);
    if (up && !d.moved) go(at(e.clientY));
  };

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.ctrlKey || e.altKey || e.metaKey) {
      if (e.key.startsWith("Arrow")) e.preventDefault();
      return;
    }
    let next: number;
    switch (e.key) {
      case "ArrowUp":
      case "ArrowRight":
        next = value + 1;
        break;
      case "ArrowDown":
      case "ArrowLeft":
        next = value - 1;
        break;
      case "PageUp":
        next = value + PAGE;
        break;
      case "PageDown":
        next = value - PAGE;
        break;
      case "Home":
        next = min;
        break;
      case "End":
        next = max;
        break;
      case "0":
        next = 0;
        break;
      case " ": // nothing to press, and the sheet must not scroll
        next = value;
        break;
      default:
        return;
    }
    e.preventDefault();
    go(next);
  };

  // React hears the wheel passively, so the sheet would scroll as well: a listener of its own.
  const wheeled = useRef(0);
  const onWheel = useEffectEvent((e: WheelEvent) => {
    if (disabled || e.ctrlKey || document.activeElement !== track.current) return;
    e.preventDefault();
    wheeled.current += e.deltaY;
    if (Math.abs(wheeled.current) < WHEEL) return;
    go(value - Math.sign(wheeled.current));
    wheeled.current = 0;
  });
  useEffect(() => {
    const el = track.current;
    if (!el) return;
    const h = (e: WheelEvent) => onWheel(e);
    el.addEventListener("wheel", h, { passive: false });
    return () => el.removeEventListener("wheel", h);
  }, []);

  return (
    <div className={cx("BandSlider", dragging && "is-dragging", disabled && "is-disabled")} style={cssVars({ "--part": part, "--zero": (0 - min) / (max - min) })}>
      <span className="BandSlider-value" aria-hidden="true">
        {shown}
      </span>
      <div
        ref={track}
        className="BandSlider-track"
        role="slider"
        tabIndex={disabled ? -1 : 0}
        aria-orientation="vertical"
        aria-label={label}
        aria-valuemin={min}
        aria-valuemax={max}
        aria-valuenow={value}
        aria-valuetext={valueText}
        aria-disabled={disabled || undefined}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={(e) => end(e, true)}
        onPointerCancel={(e) => end(e, false)}
        onDoubleClick={() => !pulled.current && go(0)}
        onKeyDown={onKeyDown}
      >
        <span className="BandSlider-line" />
        <span className="BandSlider-fill" />
        <span className="BandSlider-knob" />
      </div>
      <span className="BandSlider-name" aria-hidden="true">
        {name}
      </span>
    </div>
  );
}
