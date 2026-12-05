// The equalizer's sound (sound.ts) on a fake Web Audio: the turning down, when a context is made and
// when never, the two ways through it, and what happens when it does not run. The same sums and the
// same graph run in a real Chromium in tools/screenshot/equalizer.spec.mjs.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { BANDS, FLAT, PRESETS } from "./presets";
import { createEqualizer, createLoudest, gridFor, MISSES, START_MS, type SoundDeps, type SoundState } from "./sound";

/** One peaking filter's response at `hz`, in times: the Web Audio specification's own formula. */
function peaking(hz: number, at: number, q: number, db: number, rate: number): number {
  const w0 = (2 * Math.PI * at) / rate;
  const alpha = Math.sin(w0) / (2 * q);
  const A = 10 ** (db / 40);
  const part = (b0: number, b1: number, b2: number) => {
    const w = (2 * Math.PI * hz) / rate;
    return Math.hypot(b0 + b1 * Math.cos(w) + b2 * Math.cos(2 * w), b1 * Math.sin(w) + b2 * Math.sin(2 * w));
  };
  const c = -2 * Math.cos(w0);
  return part(1 + alpha * A, c, 1 - alpha * A) / part(1 + alpha / A, c, 1 - alpha / A);
}

class Param {
  value = 0;
  moves: [string, number, number][] = [];
  /** Where it ends up. */
  get goal() {
    return this.moves.length ? this.moves[this.moves.length - 1][1] : this.value;
  }
  cancelScheduledValues(now: number) {
    this.moves = this.moves.filter((m) => m[2] < now);
  }
  setTargetAtTime(v: number, at: number) {
    this.moves.push(["glide", v, at]);
  }
  setValueAtTime(v: number, at: number) {
    this.moves.push(["set", v, at]);
  }
}

class Node {
  to = new Set<Node>();
  gain = new Param();
  frequency = new Param();
  Q = new Param();
  type = "";
  constructor(
    readonly kind: string,
    readonly rate = 48000,
  ) {
    if (kind === "gain") this.gain.value = 1;
  }
  connect(n: Node) {
    this.to.add(n);
    return n;
  }
  disconnect(n: Node) {
    // As the browser does.
    if (!this.to.delete(n)) throw new Error("InvalidAccessError: the given destination is not connected");
  }
  getFrequencyResponse(hz: Float32Array, mag: Float32Array) {
    hz.forEach((f, i) => (mag[i] = peaking(f, this.frequency.value, this.Q.value, this.gain.value, this.rate)));
  }
}

class Context extends EventTarget {
  static made: Context[] = [];
  /** What a context does when it is asked to run. */
  static runs = true;
  state = "suspended";
  currentTime = 0;
  sampleRate = 48000;
  destination = new Node("destination");
  nodes: Node[] = [];
  resumes = 0;
  taken: unknown = null;
  constructor() {
    super();
    Context.made.push(this);
  }
  node(kind: string) {
    const n = new Node(kind, this.sampleRate);
    this.nodes.push(n);
    return n;
  }
  createGain = () => this.node("gain");
  createBiquadFilter = () => this.node("filter");
  createMediaElementSource(el: unknown) {
    this.taken = el;
    return this.node("source");
  }
  resume() {
    this.resumes++;
    if (Context.runs) this.become("running");
    return Promise.resolve();
  }
  close() {
    this.state = "closed";
    return Promise.resolve();
  }
  become(state: string) {
    if (this.state === state) return;
    this.state = state;
    this.dispatchEvent(new Event("statechange"));
  }
}

class Song extends EventTarget {
  paused = true;
  play() {
    this.paused = false;
    this.dispatchEvent(new Event("play"));
    this.dispatchEvent(new Event("playing"));
  }
  pause() {
    this.paused = true;
  }
}

/** Every context that plays moves its clock along. */
async function pass(ms: number) {
  for (let t = 0; t < ms; t += 50) {
    for (const c of Context.made) if (c.state === "running") c.currentTime += 0.05;
    await vi.advanceTimersByTimeAsync(50);
  }
}

function setUp(over: Partial<SoundDeps> = {}) {
  const states: SoundState[] = [];
  const replace = vi.fn();
  const eq = createEqualizer({ makeContext: () => new Context() as unknown as AudioContext, prepare: () => Promise.resolve("yes"), replace, onChange: (s) => states.push(s), ...over });
  const song = new Song();
  const unbind = eq.bind(song as unknown as HTMLAudioElement);
  return { eq, song, unbind, states, replace, last: () => states[states.length - 1] };
}

/** The graph of the newest context: source, dry gain, turn-down gain, filters, wet gain. */
function graph() {
  const ctx = Context.made[Context.made.length - 1];
  const source = ctx.nodes.find((n) => n.kind === "source");
  const filters = ctx.nodes.filter((n) => n.kind === "filter");
  const into = (n: Node) => ctx.nodes.find((m) => m.to.has(n));
  const wet = [...filters[filters.length - 1].to][0];
  const down = into(filters[0])!;
  const dry = ctx.nodes.find((n) => n.kind === "gain" && n !== down && n !== wet)!;
  return { ctx, source, filters, wet, down, dry };
}

const loud = PRESETS.find((p) => p.id === "bass")!.gains;

beforeEach(() => {
  vi.useFakeTimers();
  Context.made = [];
  Context.runs = true;
  vi.stubGlobal(
    "OfflineAudioContext",
    class {
      constructor(
        _channels: number,
        _length: number,
        readonly rate: number,
      ) {}
      createBiquadFilter = () => new Node("filter", this.rate);
    },
  );
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("the turning down", () => {
  const response = (gains: readonly number[], rate: number, hz: number) => 20 * Math.log10(BANDS.reduce((all, at, i) => all * peaking(hz, at, 1.41, gains[i], rate), 1));

  it("is nothing for flat and for sliders below zero, and at least the largest slider otherwise", () => {
    const loudest = createLoudest(48000);
    expect(loudest(FLAT)).toBe(0);
    expect(loudest(BANDS.map(() => -12))).toBe(0);
    expect(loudest(BANDS.map((_, i) => (i === 5 ? 12 : 0)))).toBeCloseTo(12, 1);
    // Neighbours add up: more than the largest slider.
    expect(loudest(BANDS.map((_, i) => (i === 5 || i === 6 ? 12 : 0)))).toBeGreaterThan(14);
    expect(loudest(BANDS.map(() => 12))).toBeGreaterThan(15);
  });

  it("keeps every preset, and everything boosted, at or below 0 dB everywhere, at every sound card's rate", () => {
    for (const rate of [44100, 48000, 96000, 192000]) {
      const loudest = createLoudest(rate);
      const sets = [...PRESETS.map((p) => p.gains), BANDS.map(() => 12), BANDS.map((_, i) => (i % 2 ? 12 : -12)), BANDS.map((_, i) => (i > 7 ? 12 : 0))];
      for (const gains of sets) {
        const down = loudest(gains);
        // Finer than the app's own steps, and between them.
        for (let hz = 10.37; hz < Math.min(24000, rate / 2); hz *= 1.003) expect(response(gains, rate, hz) - down, `${gains} at ${hz} Hz, ${rate}`).toBeLessThanOrEqual(0.001);
      }
    }
  });

  it("reads the response from low to high, the bands' own frequencies among them", () => {
    const grid = gridFor(44100);
    expect(grid[0]).toBeCloseTo(10, 3);
    expect(Math.max(...grid)).toBeLessThan(22050);
    for (const hz of BANDS) expect(grid).toContain(hz);
    expect(Math.max(...gridFor(16000)), "a headset's narrow sound").toBeLessThan(8000);
  });
});

describe("when there is a context", () => {
  it("never without the equalizer, and with it only once a song plays", async () => {
    const { eq, song } = setUp();
    song.play();
    eq.apply(false, loud);
    await pass(3000);
    song.pause();
    eq.apply(true, loud);
    await pass(3000);
    expect(Context.made).toHaveLength(0);
    song.play();
    await pass(100);
    expect(Context.made).toHaveLength(1);
    expect(Context.made[0].taken).toBe(song);
  });

  it("made while a song plays, it takes the sound only when it runs, and after the song may be heard", async () => {
    let ready = (_: "yes") => {};
    const { eq, song } = setUp({ prepare: () => new Promise((r) => (ready = r)) });
    song.play();
    eq.apply(true, loud);
    await pass(100);
    expect(Context.made[0].state).toBe("running");
    expect(Context.made[0].taken).toBeNull();
    ready("yes");
    await pass(100);
    expect(Context.made[0].taken).toBe(song);
    song.play();
    await pass(100);
    expect(Context.made, "one for the whole run").toHaveLength(1);
  });

  it("the song plays straight on while the browser keeps the context waiting, and it is tried again", async () => {
    Context.runs = false;
    const { eq, song, last, replace } = setUp();
    eq.apply(true, loud);
    song.play();
    await pass(START_MS + 100);
    expect([Context.made[0].taken, Context.made[0].state, last()]).toEqual([null, "closed", { trouble: true, down: 0 }]);
    Context.runs = true;
    song.play();
    await pass(100);
    expect(Context.made[1].taken).toBe(song);
    expect(last()?.trouble).toBe(false);
    expect(replace).not.toHaveBeenCalled();
  });

  it("switched off before it ran, or a song that may not be heard, leaves the song alone", async () => {
    Context.runs = false;
    const a = setUp();
    a.eq.apply(true, loud);
    a.song.play();
    await pass(100);
    a.eq.apply(false, loud);
    Context.made[0].become("running");
    await pass(100);
    expect([Context.made[0].taken, Context.made[0].state, a.states]).toEqual([null, "closed", []]);
    Context.runs = true;
    const no = vi.fn((): Promise<"later" | "no"> => Promise.resolve("later"));
    const b = setUp({ prepare: no });
    b.eq.apply(true, loud);
    b.song.play();
    await pass(100);
    expect([Context.made[1].taken, Context.made[1].state, b.states]).toEqual([null, "closed", []]);
    // "later": the next start tries again; "no": no start does, only the switch.
    no.mockResolvedValue("no");
    b.song.play();
    await pass(100);
    const asked = no.mock.calls.length;
    expect(b.last()).toEqual({ trouble: true, down: 0 });
    b.song.play();
    await pass(100);
    expect(no).toHaveBeenCalledTimes(asked);
    b.eq.apply(false, loud);
    b.eq.apply(true, loud);
    await pass(100);
    expect(no).toHaveBeenCalledTimes(asked + 1);
    const c = setUp({ makeContext: () => { throw new Error("no Web Audio"); } });
    c.eq.apply(true, loud);
    c.song.play();
    await pass(100);
    expect(c.last()).toEqual({ trouble: true, down: 0 });
  });
});

describe("the graph", () => {
  it("on: down, ten filters, the wet way; off: the dry way at exactly 1 and the filters cut off; always gliding", async () => {
    const { eq, song, last } = setUp();
    eq.apply(true, loud);
    song.play();
    await pass(100);
    const { ctx, source, filters, wet, down, dry } = graph();
    expect(filters.map((f) => [f.type, f.frequency.value, f.Q.value, f.gain.goal])).toEqual(BANDS.map((hz, i) => ["peaking", hz, 1.41, loud[i]]));
    filters.slice(1).forEach((f, i) => expect(filters[i].to.has(f)).toBe(true));
    expect([wet.gain.goal, dry.gain.goal]).toEqual([1, 0]);
    expect([...source!.to]).toEqual([dry, down]);
    expect([wet.to.has(ctx.destination), dry.to.has(ctx.destination)]).toEqual([true, true]);
    expect(20 * Math.log10(down.gain.goal)).toBeCloseTo(-last()!.down, 6);
    expect(last()!.down).toBeGreaterThan(6);

    eq.apply(true, FLAT);
    expect(filters.every((f) => f.gain.goal === 0)).toBe(true);
    expect(down.gain.goal).toBe(1);

    eq.apply(false, FLAT);
    expect([wet.gain.goal, dry.gain.goal]).toEqual([0, 1]);
    expect(source!.to.has(down), "still heard while it fades").toBe(true);
    await pass(500);
    expect([...source!.to], "source, dry gain of 1, speakers").toEqual([dry]);

    eq.apply(true, loud);
    expect(source!.to.has(down)).toBe(true);
    // Off and at once on again: the cut that was coming does not come.
    eq.apply(false, loud);
    eq.apply(true, loud);
    await pass(500);
    expect(source!.to.has(down)).toBe(true);
    for (const p of [...filters, wet, dry, down].map((n) => n.gain)) {
      const [glide, set] = p.moves.slice(-2);
      expect([glide[0], set[0], set[1] === glide[1], set[2] > glide[2]]).toEqual(["glide", "set", true, true]);
    }
  });
});

it("the sliders change while it is off (Undo of a deleted preset): cut off once, and in again with the switch", async () => {
  const { eq, song } = setUp();
  eq.apply(true, loud);
  song.play();
  await pass(100);
  const { source, down, dry } = graph();
  eq.apply(false, loud);
  await pass(500);
  eq.apply(false, FLAT);
  await pass(500);
  expect([...source!.to]).toEqual([dry]);
  eq.apply(true, FLAT);
  expect(source!.to.has(down)).toBe(true);
});

describe("a context that stops", () => {
  async function running() {
    const all = setUp();
    all.eq.apply(true, loud);
    all.song.play();
    await pass(2000);
    return { ...all, ctx: Context.made[0] };
  }

  it("is asked to go on: at once, at the next play", async () => {
    const { song, ctx, replace } = await running();
    ctx.become("suspended");
    expect(ctx.state).toBe("running");
    song.pause();
    ctx.become("suspended");
    expect(ctx.state, "nothing plays: it may rest").toBe("suspended");
    song.play();
    expect(ctx.state).toBe("running");
    await pass(3000);
    expect(replace).not.toHaveBeenCalled();
  });

  it("that cannot go on is left with its element: the fresh one plays straight, until it is switched on again", async () => {
    const { eq, song, ctx, replace, last, unbind } = await running();
    Context.runs = false;
    ctx.become("suspended");
    await pass(START_MS + 100);
    expect(replace, "once more first").not.toHaveBeenCalled();
    await pass(START_MS * (MISSES - 1));
    expect(replace).toHaveBeenCalledTimes(1);
    expect([ctx.state, last()]).toEqual(["closed", { trouble: true, down: 0 }]);
    unbind();
    const fresh = new Song();
    eq.bind(fresh as unknown as HTMLAudioElement);
    Context.runs = true;
    fresh.play();
    song.play();
    await pass(2000);
    expect(Context.made, "not again by itself").toHaveLength(1);
    eq.apply(false, loud);
    expect(last()).toEqual({ trouble: false, down: 0 });
    eq.apply(true, loud);
    await pass(100);
    expect(Context.made[1].taken).toBe(fresh);
  });

  it("one that says it runs but stands still is lost too", async () => {
    const { ctx, song, replace } = await running();
    Object.defineProperty(ctx, "currentTime", { value: 5 });
    song.play();
    await vi.advanceTimersByTimeAsync(START_MS * MISSES + 100);
    expect(replace).toHaveBeenCalledTimes(1);
  });

  it("the system takes the sound away for a while (a call): it waits, unless a song is started", async () => {
    const { ctx, song, replace } = await running();
    Context.runs = false;
    ctx.become("interrupted");
    await pass(20000);
    expect(replace).not.toHaveBeenCalled();
    song.play();
    await pass(START_MS * MISSES + 100);
    expect(replace).toHaveBeenCalledTimes(1);
  });
});
