// The equalizer's sound: the audio element's way through the Web Audio API. Plain functions, no
// React (hooks/useEqualizer.ts owns one; sound.test.ts drives it with a fake context).
//
//   element -> source -+-> dry gain -------------------------------> speakers
//                      +-> turn-down gain -> 10 filters -> wet gain -> speakers
//
// Off is the dry way alone, at a gain of exactly 1, with the filters cut off; on is the wet way alone.
//
// The element's sound cannot be taken back out of a context, and a context that does not run makes
// the element silent. So nothing exists until the equalizer is on AND a song plays; the source is
// made only once its context really runs (until then, and when it never does, the song plays
// straight, as without an equalizer); and a context that stops and cannot be started again is left
// behind with its element: the app gets a fresh element (`replace`) and the song goes on there
// without the equalizer, until the user switches it on again.
import { BAND_Q, BANDS, FLAT, type Gains } from "./presets";

/** How fast a change comes in: about 45 ms to hear it whole, slow enough not to click. */
const GLIDE = 0.015;
/** The later half of a change (chain.set): about 180 ms. */
const SLOW_GLIDE = 4 * GLIDE;
/** After this many glides a value is set for good (the glide itself only comes closer and closer). */
const SETTLED = 20;
/** How long a context may take to start, and to prove that it runs while a song plays. */
export const START_MS = 1500;
/** So many times in a row it may fail that proof (a PC that wakes up needs a moment). */
export const MISSES = 2;

/** Moves a value without a click; a newer move takes over from wherever this one is. */
function glide(param: AudioParam, to: number, now: number, pace = GLIDE) {
  param.cancelScheduledValues(now);
  param.setTargetAtTime(to, now, pace);
  param.setValueAtTime(to, now + pace * SETTLED);
}

/** The frequencies the response is read at: 1024 steps over what can be heard, and the bands' own. */
export function gridFor(rate: number): Float32Array<ArrayBuffer> {
  const low = 10;
  const high = Math.min(24000, rate * 0.499);
  const steps = Array.from({ length: 1024 }, (_, i) => low * (high / low) ** (i / 1023));
  return new Float32Array([...steps, ...BANDS.filter((hz) => hz < high)]);
}

function makeFilters(ctx: BaseAudioContext): BiquadFilterNode[] {
  return BANDS.map((hz) => {
    const f = ctx.createBiquadFilter();
    f.type = "peaking";
    f.frequency.value = hz;
    f.Q.value = BAND_Q;
    f.gain.value = 0;
    return f;
  });
}

/**
 * How loud the loudest frequency gets with these sliders, in decibels, rounded up to a tenth; 0 when
 * none gets louder. It is the real response of all the bands together (neighbours add up), read from
 * filters of their own that no sound goes through: those in use may still be moving.
 */
export function createLoudest(rate: number) {
  // Its clock stands still, so setting a filter again and again leaves nothing behind.
  const filters = makeFilters(new OfflineAudioContext(1, 1, rate));
  const grid = gridFor(rate);
  const mag = new Float32Array(grid.length);
  const phase = new Float32Array(grid.length);
  return (gains: Gains): number => {
    const all = new Float32Array(grid.length).fill(1);
    filters.forEach((f, i) => {
      f.gain.value = gains[i];
      f.getFrequencyResponse(grid, mag, phase);
      for (let k = 0; k < all.length; k++) all[k] *= mag[k];
    });
    const db = 20 * Math.log10(all.reduce((a, b) => Math.max(a, b), 0));
    return db > 0.01 ? Math.ceil(db * 10 - 0.001) / 10 : 0;
  };
}

/** The wet way: turned down, then the ten filters. */
export function createChain(ctx: BaseAudioContext) {
  const input = ctx.createGain();
  const filters = makeFilters(ctx);
  const loudest = createLoudest(ctx.sampleRate);
  filters.reduce<AudioNode>((from, f) => (from.connect(f), f), input);
  return {
    input,
    output: filters[filters.length - 1] as AudioNode,
    /** Moves to these sliders; returns by how many decibels the sound is turned down for them. */
    set(gains: Gains): number {
      const down = loudest(gains);
      const level = 10 ** (-down / 20);
      // Turned down ahead of the filters and up again behind them: on the way, too, nothing is louder.
      const quieter = level < input.gain.value;
      glide(input.gain, level, ctx.currentTime, quieter ? GLIDE : SLOW_GLIDE);
      filters.forEach((f, i) => glide(f.gain, gains[i], ctx.currentTime, quieter ? SLOW_GLIDE : GLIDE));
      return down;
    },
  };
}

/** The parts of an audio element this needs. */
export type SoundElement = Pick<HTMLMediaElement, "paused" | "addEventListener" | "removeEventListener">;

export interface SoundState {
  /** On, but it cannot run now: the song plays without it. */
  trouble: boolean;
  /** By how many decibels the sound is turned down, so that boosted bands do not crackle. */
  down: number;
}

export interface SoundDeps {
  makeContext: () => AudioContext;
  /**
   * Makes the loaded song one the context may hear (the PC's files: another origin). "later": not
   * this song, the next start tries again; "no": not before the user switches it on again.
   */
  prepare: () => Promise<"yes" | "later" | "no">;
  /** The way through the context is lost: a fresh element takes over, the song where it was. */
  replace: () => void;
  onChange: (state: SoundState) => void;
}

interface Live {
  ctx: AudioContext;
  source: AudioNode;
  chain: ReturnType<typeof createChain>;
  dry: GainNode;
  wet: GainNode;
  /** The source goes to the filters (cutting a way that is not there is an error). */
  joined: boolean;
  cut: ReturnType<typeof setTimeout> | undefined;
}

/** Resolves once the context runs, or after START_MS with whether it does. */
function runs(ctx: AudioContext): Promise<boolean> {
  return new Promise((resolve) => {
    const done = () => {
      clearTimeout(limit);
      ctx.removeEventListener("statechange", look);
      resolve(ctx.state === "running");
    };
    const look = () => ctx.state === "running" && done();
    const limit = setTimeout(done, START_MS);
    ctx.addEventListener("statechange", look);
    ctx.resume().catch(() => {});
    look();
  });
}

const close = (ctx: AudioContext | null | undefined) => void ctx?.close().catch(() => {});

export function createEqualizer(d: SoundDeps) {
  let el: SoundElement | null = null;
  let want: { on: boolean; gains: Gains } = { on: false, gains: FLAT };
  let live: Live | null = null;
  let starting = false;
  // The context was lost, or the songs may not be heard: not again before the user switches the
  // equalizer on once more.
  let lost = false;
  // A song was started since the context last proved that it runs.
  let pressed = false;
  let missed = 0;
  let looking: ReturnType<typeof setTimeout> | undefined;
  let state: SoundState = { trouble: false, down: 0 };

  function report(next: Partial<SoundState>) {
    const s = { ...state, ...next };
    if (s.trouble === state.trouble && s.down === state.down) return;
    state = s;
    d.onChange(s);
  }

  const playing = () => !!el && !el.paused;

  /** Puts the graph where `want` says. */
  function update() {
    if (!live) return;
    const { ctx, source, chain, dry, wet } = live;
    clearTimeout(live.cut);
    if (want.on) {
      source.connect(chain.input); // once more is the same connection
      live.joined = true;
      report({ down: chain.set(want.gains), trouble: false });
    }
    glide(dry.gain, want.on ? 0 : 1, ctx.currentTime);
    glide(wet.gain, want.on ? 1 : 0, ctx.currentTime);
    if (want.on) return;
    report({ down: 0, trouble: false });
    const at = live;
    // Nothing of the filters is heard any more: they need not run.
    live.cut = setTimeout(() => {
      if (live !== at || !at.joined) return;
      at.joined = false;
      source.disconnect(chain.input);
    }, GLIDE * SETTLED * 1000 + 50);
  }

  /** Takes the element's sound through `ctx`. */
  function connect(ctx: AudioContext, element: SoundElement): Live {
    const chain = createChain(ctx);
    const dry = ctx.createGain();
    const wet = ctx.createGain();
    wet.gain.value = 0;
    dry.connect(ctx.destination);
    chain.output.connect(wet).connect(ctx.destination);
    // From here on the element is heard through the context alone.
    const source = ctx.createMediaElementSource(element as HTMLMediaElement);
    source.connect(dry);
    return { ctx, source, chain, dry, wet, joined: false, cut: undefined };
  }

  async function start() {
    const element = el;
    if (!element || live || starting || lost) return;
    starting = true;
    const wanted = () => want.on && el === element;
    let ctx: AudioContext | null = null;
    // Nothing is wrong, only the moment.
    let later = false;
    try {
      ctx = d.makeContext();
      const opened = ctx;
      const ready = (await runs(opened)) && wanted() ? await d.prepare() : "";
      later = ready === "later";
      if (ready === "no") lost = true;
      if (ready === "yes" && wanted() && opened.state === "running") {
        live = connect(opened, element);
        ctx = null;
        opened.addEventListener("statechange", () => live?.ctx === opened && playing() && keep());
      }
    } catch {
      /* no Web Audio here, or it would not take the element: the song plays on without it */
    }
    starting = false;
    close(ctx);
    if (live) {
      update();
      keep();
    } else if (wanted()) report({ trouble: !later, down: 0 });
    else if (want.on && playing()) void start(); // a fresh element came while this one started
  }

  /** A song plays (or is about to): the context must run with it. */
  function keep() {
    if (!live) {
      if (want.on) void start();
      return;
    }
    if (live.ctx.state !== "running") live.ctx.resume().catch(() => {});
    clearTimeout(looking);
    const { ctx } = live;
    const before = ctx.currentTime;
    looking = setTimeout(() => {
      if (live?.ctx !== ctx || !playing()) return;
      if (ctx.state === "running" && ctx.currentTime > before) {
        pressed = false;
        missed = 0;
      }
      // The system took the sound away (a call) and gives it back itself; a song started meanwhile
      // must be heard all the same.
      else if ((ctx.state as string) === "interrupted" && !pressed) keep();
      else if (++missed < MISSES) keep();
      else giveUp();
    }, START_MS);
  }

  function giveUp() {
    const ctx = live?.ctx;
    clearTimeout(live?.cut);
    live = null;
    lost = true;
    missed = 0;
    report({ trouble: want.on, down: 0 });
    d.replace();
    close(ctx);
  }

  const onPlay = () => {
    pressed = true;
    keep();
  };
  const onPlaying = () => keep();
  const onVisible = () => playing() && keep();

  return {
    /** The element the songs play in; a fresh one leaves the old one's context behind. */
    bind(element: SoundElement): () => void {
      el = element;
      element.addEventListener("play", onPlay);
      element.addEventListener("playing", onPlaying);
      if (typeof document !== "undefined") document.addEventListener("visibilitychange", onVisible);
      return () => {
        element.removeEventListener("play", onPlay);
        element.removeEventListener("playing", onPlaying);
        if (typeof document !== "undefined") document.removeEventListener("visibilitychange", onVisible);
        clearTimeout(looking);
        clearTimeout(live?.cut);
        close(live?.ctx);
        live = null;
        el = null;
      };
    },
    /** The user's settings. Nothing is made for them before a song plays with the equalizer on. */
    apply(on: boolean, gains: Gains) {
      if (on && !want.on) lost = false; // switched on (again): another try
      want = { on, gains };
      if (live) update();
      else if (on && playing()) void start();
      else if (!on) report({ trouble: false, down: 0 });
    },
  };
}
