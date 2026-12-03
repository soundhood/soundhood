// The equalizer's numbers and words (presets.ts) and what it is set to (settings.ts): choosing,
// moving a slider, Reset, the own presets and their names, and what is read back from the store.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { BANDS, bandName, bandSpoken, clampDb, dbName, dbSpoken, PRESETS, RANGE } from "./presets";
import * as S from "./settings";

const start = S.DEFAULT_SETTINGS;
const gains = (...g: number[]) => [...g, ...Array(BANDS.length - g.length).fill(0)];
/** Through the store and back, as JSON. */
const stored = (s: S.EqSettings) => S.fromStored(JSON.parse(JSON.stringify(S.toStored(s))));

describe("the presets", () => {
  it("are the ones agreed on, each with one whole number in range per band", () => {
    expect(PRESETS.map((p) => p.name)).toEqual(["Flat", "Bass boost", "Treble boost", "Vocal", "Rock", "Pop", "Electronic", "Hip-Hop", "Jazz", "Classical", "Acoustic", "Small speakers", "Night"]);
    expect(new Set(PRESETS.map((p) => p.id)).size).toBe(PRESETS.length);
    expect(BANDS).toEqual([31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000]);
    for (const p of PRESETS) {
      expect(p.gains, p.name).toHaveLength(BANDS.length);
      for (const g of p.gains) expect(Number.isInteger(g) && Math.abs(g) <= RANGE, `${p.name}: ${g}`).toBe(true);
    }
    expect(new Set(PRESETS.map((p) => p.gains.join())).size, "no two alike").toBe(PRESETS.length);
  });

  it("says bands and decibels in words", () => {
    expect(BANDS.map(bandName).join(" ")).toBe("31 62 125 250 500 1k 2k 4k 8k 16k");
    expect([62, 1000, 16000].map(bandSpoken)).toEqual(["62 hertz", "1 kilohertz", "16 kilohertz"]);
    expect([4, 1, 0, -1, -12].map(dbName)).toEqual(["+4", "+1", "0", "-1", "-12"]);
    expect([4, 1, 0, -1, -12].map(dbSpoken)).toEqual(["plus 4 decibels", "plus 1 decibel", "0 decibels", "minus 1 decibel", "minus 12 decibels"]);
    expect([13, -99, 2.4, -0.2, NaN].map(clampDb)).toEqual([12, -12, 2, 0, 0]);
  });
});

describe("choosing and moving", () => {
  it("takes a preset's sliders; one that is not there changes nothing", () => {
    const rock = S.choose(start, "rock");
    expect(S.presetName(rock)).toBe("Rock");
    expect(S.gainsOf(rock)).toEqual([5, 4, 2, -1, -2, -1, 1, 3, 4, 4]);
    expect(S.choose(start, "nothing")).toBe(start);
    expect(S.choose(start, S.CUSTOM), "there is no Custom yet").toBe(start);
  });

  it("a moved slider makes it Custom, Reset goes back to the preset, Custom stays to choose", () => {
    const moved = S.moveBand(S.choose(start, "rock"), 0, 9);
    expect([S.presetName(moved), moved.base, S.gainsOf(moved)[0], S.gainsOf(moved)[1]]).toEqual(["Custom", "rock", 9, 4]);
    expect(S.gainsOf(S.choose(start, "rock"))[0], "the preset itself is untouched").toBe(5);
    const back = S.reset(moved);
    expect(S.presetName(back)).toBe("Rock");
    expect(S.choices(back)[0]).toEqual({ id: "custom", name: "Custom", own: false });
    expect(S.gainsOf(S.choose(back, S.CUSTOM))[0]).toBe(9);
    expect(S.reset(start)).toBe(start);
    expect(S.moveBand(start, 3, 0.2), "no whole step").toBe(start);
    expect(S.moveBand(start, 10, 3)).toBe(start);
    expect(S.gainsOf(S.moveBand(start, 9, 40))[9]).toBe(12);
  });
});

describe("own presets", () => {
  const party = S.saveAs(S.moveBand(start, 0, 9), "  Party   time ");

  it("are saved under a tidy name, chosen, and listed before the built-in ones", () => {
    expect(S.presetName(party)).toBe("Party time");
    expect(S.choices(party).slice(0, 3).map((c) => c.name)).toEqual(["Custom", "Party time", "Flat"]);
    expect(S.gainsOf(party)).toEqual(gains(9));
    const again = S.saveAs(S.moveBand(party, 0, 3), "PARTY time");
    expect(again.own).toEqual([{ name: "PARTY time", gains: gains(3) }]);
    expect([again.preset, again.base]).toEqual(["own:PARTY time", "own:PARTY time"]);
  });

  it("checks the name", () => {
    const of = (n: string) => S.nameProblem(party, n);
    expect([of(" "), of("rock"), of("CUSTOM"), of("Party TIME"), of("x".repeat(40)), of("x".repeat(41)), of("ä".repeat(40)), of("My own")]).toEqual(["empty", "builtIn", "builtIn", "used", "", "long", "", ""]);
    for (const bad of ["", "Rock", "x".repeat(41)]) expect(S.saveAs(party, bad)).toBe(party);
  });

  it("are deleted, and come back where they were", () => {
    const two = S.saveAs(S.choose(party, "jazz"), "Quiet");
    const gone = S.removeOwn(S.choose(two, "own:Party time"), "Party time");
    expect([S.presetName(gone), gone.own.map((p) => p.name)]).toEqual(["Flat", ["Quiet"]]);
    const was = S.choose(two, "own:Party time");
    const back = S.restoreOwn(gone, two.own[0], was);
    expect([S.presetName(back), back.own.map((p) => p.name)]).toEqual(["Party time", ["Party time", "Quiet"]]);
    // Something else was chosen, and the name taken, meanwhile.
    const later = S.restoreOwn(S.saveAs(S.choose(gone, "pop"), "party time"), two.own[0], was);
    expect([S.presetName(later), later.own.map((p) => p.name)]).toEqual(["party time", ["Party time 2", "Quiet", "party time"]]);
    // Custom made from a preset that is gone: Reset goes to flat.
    const moved = S.moveBand(party, 1, 1);
    const orphan = S.removeOwn(moved, "Party time");
    expect(S.presetName(S.reset(orphan))).toBe("Flat");
    // Back, it is where Reset goes again, unless a slider was moved meanwhile, from another preset.
    expect(S.presetName(S.reset(S.restoreOwn(orphan, moved.own[0], moved)))).toBe("Party time");
    const chosen = S.choose(moved, "own:Party time");
    const undone = S.restoreOwn(S.removeOwn(chosen, "Party time"), moved.own[0], chosen);
    expect([S.presetName(undone), S.presetName(S.reset(S.choose(undone, S.CUSTOM)))]).toEqual(["Party time", "Party time"]);
    const other = S.moveBand(S.removeOwn(chosen, "Party time"), 3, 2);
    expect(S.presetName(S.reset(S.restoreOwn(other, moved.own[0], chosen)))).toBe("Flat");
  });
});

describe("what is stored", () => {
  it("comes back as it was", () => {
    let s = S.saveAs(S.moveBand({ ...start, on: true }, 2, -5), "Mine");
    expect(stored(s)).toEqual(s);
    s = S.moveBand(s, 9, 12);
    expect(stored(s)).toEqual(s);
    expect(S.toStored(s).version).toBe(1);
  });

  it("a broken or newer value is Flat and off, and what of it can be read is kept", () => {
    for (const raw of [undefined, null, 5, "x", [], {}, { version: 2, on: true, preset: "rock" }, { version: "1", on: true, preset: "rock" }]) {
      expect(S.fromStored(raw), JSON.stringify(raw)).toEqual(start);
    }
    const good = { version: 1, on: true, preset: "rock", base: "rock", custom: null, own: [] };
    expect(S.fromStored(good)).toMatchObject({ on: true, preset: "rock" });
    for (const bad of [{ preset: "gone" }, { preset: 3 }, { on: "yes" }, { preset: "custom" }, { preset: "custom", custom: gains(13) }, { preset: "custom", custom: [1, 2] }, { preset: "custom", custom: gains(NaN) }, { preset: "own:Mine", own: [{ name: "Mine", gains: ["3"] }] }]) {
      expect(S.fromStored({ ...good, ...bad }), JSON.stringify(bad)).toMatchObject({ on: false, preset: "flat" });
    }
    const own = [{ name: "Mine", gains: gains(3) }, null, 7, { name: "mine", gains: gains(1) }, { name: "Rock", gains: gains(1) }, { name: " x", gains: gains(1) }, { name: "Two", gains: gains(1.4) }];
    const read = S.fromStored({ ...good, preset: "own:Nobody", own });
    expect([read.on, read.preset, read.own]).toEqual([false, "flat", [{ name: "Mine", gains: gains(3) }, { name: "Two", gains: gains(1) }]]);
    expect(S.fromStored({ ...good, base: "gone" }).base).toBe("flat");
  });
});
