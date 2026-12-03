// The equalizer's numbers and words: the ten bands, the built-in presets, what a band is called.
// Plain data and functions, no React and no sound.

/** The middle of each band, in hertz, low to high. */
export const BANDS = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000] as const;

/** A band goes this many decibels up or down. */
export const RANGE = 12;

/** How wide each band's filter is: at this value neighbours meet about halfway. */
export const BAND_Q = 1.41;

/** One whole number of decibels per band. */
export type Gains = readonly number[];

export interface Preset {
  id: string;
  name: string;
  gains: Gains;
}

export const FLAT: Gains = BANDS.map(() => 0);

const preset = (id: string, name: string, ...gains: number[]): Preset => ({ id, name, gains });

export const PRESETS: readonly Preset[] = [
  //                                     31  62 125 250 500  1k  2k  4k  8k 16k
  preset("flat", "Flat", /*           */ 0, 0, 0, 0, 0, 0, 0, 0, 0, 0),
  preset("bass", "Bass boost", /*     */ 6, 5, 4, 2, 0, 0, 0, 0, 0, 0),
  preset("treble", "Treble boost", /* */ 0, 0, 0, 0, 0, 1, 2, 4, 5, 6),
  preset("vocal", "Vocal", /*         */ -3, -2, -1, 1, 3, 4, 4, 2, 0, -1),
  preset("rock", "Rock", /*           */ 5, 4, 2, -1, -2, -1, 1, 3, 4, 4),
  preset("pop", "Pop", /*             */ -1, 1, 3, 4, 3, 1, 0, 0, 1, 1),
  preset("electronic", "Electronic", /**/ 5, 4, 2, 0, -2, 1, 1, 2, 4, 5),
  preset("hiphop", "Hip-Hop", /*      */ 5, 5, 3, 2, -1, -1, 1, 0, 2, 3),
  preset("jazz", "Jazz", /*           */ 3, 2, 1, 2, -1, -1, 0, 1, 2, 3),
  preset("classical", "Classical", /* */ 3, 2, 1, 1, 0, 0, -1, 1, 2, 3),
  preset("acoustic", "Acoustic", /*   */ 3, 3, 2, 1, 1, 1, 2, 2, 2, 1),
  // Such speakers cannot play the lowest sounds: the bass just above those is raised instead.
  preset("small", "Small speakers", /**/ -6, -3, 4, 4, 2, 0, 1, 2, 3, 2),
  // Little that carries through walls, nothing sharp; voices stay clear.
  preset("night", "Night", /*         */ -8, -6, -3, 0, 1, 2, 2, 1, -2, -4),
];

/** A whole number of decibels within the range (never "minus zero"). */
export const clampDb = (db: number): number => Math.round(Math.max(-RANGE, Math.min(RANGE, db || 0))) || 0;

/** Under a slider: "62", "1k". */
export const bandName = (hz: number): string => (hz >= 1000 ? `${hz / 1000}k` : String(hz));

/** Read out: "62 hertz", "1 kilohertz". */
export const bandSpoken = (hz: number): string => (hz >= 1000 ? `${hz / 1000} kilohertz` : `${hz} hertz`);

/** Over a slider: "+4", "0", "-3". */
export const dbName = (db: number): string => (db > 0 ? `+${db}` : String(db));

/** Read out: "plus 4 decibels". */
export const dbSpoken = (db: number): string => {
  if (db === 0) return "0 decibels";
  return `${db > 0 ? "plus" : "minus"} ${Math.abs(db)} ${Math.abs(db) === 1 ? "decibel" : "decibels"}`;
};
