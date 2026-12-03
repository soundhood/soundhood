// What the equalizer is set to: on or off, the chosen preset, the sliders moved by hand ("Custom")
// and the user's own presets. Plain functions from one state to the next; hooks/useEqualizer.ts
// holds the state and stores it. What is stored is read with care: a value that is broken, or that
// a newer version of the app wrote, gives Flat and off, and stays in the store as it is until the
// user changes something.
import { BANDS, clampDb, FLAT, PRESETS, RANGE, type Gains } from "./presets";

/** The settings store's key, and the version of what is under it. */
export const KEY_EQUALIZER = "equalizer";
export const EQUALIZER_VERSION = 1;

/** An own preset's name has at most this many letters. */
export const NAME_MAX = 40;

export const CUSTOM = "custom";
const OWN = "own:";

export interface OwnPreset {
  name: string;
  gains: Gains;
}

export interface EqSettings {
  on: boolean;
  /** A built-in preset's id, ownId(name), or CUSTOM. */
  preset: string;
  /** The preset Custom was made from: where Reset goes. */
  base: string;
  /** The sliders moved by hand; null until one was. */
  custom: Gains | null;
  /** The user's own presets, oldest first. */
  own: readonly OwnPreset[];
}

export const DEFAULT_SETTINGS: EqSettings = { on: false, preset: "flat", base: "flat", custom: null, own: [] };

export const ownId = (name: string): string => OWN + name;

/** The own preset an id stands for, or null. */
export const ownOf = (s: EqSettings, id: string): OwnPreset | null => s.own.find((p) => ownId(p.name) === id) ?? null;

/** The preset an id stands for, built in or own; null for Custom and for one that is not there. */
const presetOf = (s: EqSettings, id: string) => PRESETS.find((p) => p.id === id) ?? ownOf(s, id);

/** Where the sliders stand now. */
export const gainsOf = (s: EqSettings): Gains => (s.preset === CUSTOM ? s.custom : presetOf(s, s.preset)?.gains) ?? FLAT;

/** The chosen preset's name. */
export const presetName = (s: EqSettings): string => (s.preset === CUSTOM ? "Custom" : (presetOf(s, s.preset)?.name ?? "Flat"));

/** Every preset to choose from: Custom once there is one, the user's own, the built-in ones. */
export const choices = (s: EqSettings): { id: string; name: string; own: boolean }[] => [
  ...(s.custom ? [{ id: CUSTOM, name: "Custom", own: false }] : []),
  ...s.own.map((p) => ({ id: ownId(p.name), name: p.name, own: true })),
  ...PRESETS.map((p) => ({ id: p.id, name: p.name, own: false })),
];

export const choose = (s: EqSettings, id: string): EqSettings => (choices(s).some((c) => c.id === id) ? { ...s, preset: id } : s);

/** A slider was moved: the sliders are the user's now ("Custom"), from the preset they stood at. */
export function moveBand(s: EqSettings, band: number, to: number): EqSettings {
  const gains = gainsOf(s);
  const db = clampDb(to);
  if (band < 0 || band >= BANDS.length || gains[band] === db) return s;
  return {
    ...s,
    custom: gains.map((g, i) => (i === band ? db : g)),
    base: s.preset === CUSTOM ? s.base : s.preset,
    preset: CUSTOM,
  };
}

/** The sliders back to the preset they were moved from (flat when it is gone); Custom stays in the list. */
export const reset = (s: EqSettings): EqSettings => (s.preset === CUSTOM ? { ...s, preset: presetOf(s, s.base) ? s.base : "flat" } : s);

const same = (a: string, b: string) => a.toLocaleLowerCase() === b.toLocaleLowerCase();
const tidy = (name: string) => name.trim().replace(/\s+/g, " ");

/** The own preset that has this name already, in any case of letters. */
export const namesake = (s: EqSettings, name: string): OwnPreset | null => s.own.find((p) => same(p.name, tidy(name))) ?? null;

export type NameProblem = "" | "empty" | "builtIn" | "long" | "used";

/** What is wrong with a new preset's name; a "used" one may be replaced. */
export function nameProblem(s: EqSettings, name: string): NameProblem {
  const n = tidy(name);
  if (!n) return "empty";
  if ([...n].length > NAME_MAX) return "long";
  if (same(n, "Custom") || PRESETS.some((p) => same(p.name, n))) return "builtIn";
  return namesake(s, n) ? "used" : "";
}

/** The sliders as an own preset under `name`, in the place of the one that has that name. */
export function saveAs(s: EqSettings, name: string): EqSettings {
  const problem = nameProblem(s, name);
  if (problem && problem !== "used") return s;
  const entry: OwnPreset = { name: tidy(name), gains: gainsOf(s) };
  const old = namesake(s, name);
  const id = ownId(entry.name);
  return {
    ...s,
    own: old ? s.own.map((p) => (p === old ? entry : p)) : [...s.own, entry],
    preset: id,
    // The replaced name may have had other capital letters.
    base: old && s.base === ownId(old.name) ? id : s.base,
  };
}

/** Takes an own preset out; the one in use leaves the sound flat. */
export function removeOwn(s: EqSettings, name: string): EqSettings {
  const id = ownId(name);
  return {
    ...s,
    own: s.own.filter((p) => p.name !== name),
    preset: s.preset === id ? "flat" : s.preset,
    base: s.base === id ? "flat" : s.base,
  };
}

/**
 * Undo of removeOwn on `before`: back in its place, chosen again while the sound is still flat, and
 * Reset's goal again while no slider was moved from another preset.
 */
export function restoreOwn(s: EqSettings, preset: OwnPreset, before: EqSettings): EqSettings {
  const at = before.own.indexOf(preset);
  const was = ownId(preset.name);
  let name = preset.name;
  // A new one was saved under its name meanwhile: both stay.
  for (let n = 2; namesake(s, name); n++) {
    const end = ` ${n}`;
    name = [...preset.name].slice(0, NAME_MAX - end.length).join("") + end;
  }
  return {
    ...s,
    own: [...s.own.slice(0, at), { ...preset, name }, ...s.own.slice(at)],
    preset: before.preset === was && s.preset === "flat" ? ownId(name) : s.preset,
    base: before.base === was && s.custom === before.custom ? ownId(name) : s.base,
  };
}

/** What goes into the settings store. */
export const toStored = (s: EqSettings) => ({ version: EQUALIZER_VERSION, ...s });

const isGains = (v: unknown): v is number[] =>
  Array.isArray(v) && v.length === BANDS.length && v.every((g) => typeof g === "number" && Math.abs(g) <= RANGE);

/** What was stored, as far as it can be trusted. */
export function fromStored(raw: unknown): EqSettings {
  if (!raw || typeof raw !== "object") return DEFAULT_SETTINGS;
  const v = raw as Record<string, unknown>;
  if (v.version !== EQUALIZER_VERSION) return DEFAULT_SETTINGS;
  let s: EqSettings = { ...DEFAULT_SETTINGS, custom: isGains(v.custom) ? v.custom.map(clampDb) : null };
  for (const p of Array.isArray(v.own) ? (v.own as unknown[]) : []) {
    const { name, gains } = (p ?? {}) as { name?: unknown; gains?: unknown };
    if (typeof name !== "string" || name !== tidy(name) || nameProblem(s, name) || !isGains(gains)) continue;
    s = { ...s, own: [...s.own, { name, gains: gains.map(clampDb) }] };
  }
  const known = (id: unknown): id is string => typeof id === "string" && choices(s).some((c) => c.id === id);
  // What it was set to cannot be read: Flat and off, with the own presets that could be.
  if (typeof v.on !== "boolean" || !known(v.preset)) return s;
  return { ...s, on: v.on, preset: v.preset, base: known(v.base) && v.base !== CUSTOM ? v.base : "flat" };
}
