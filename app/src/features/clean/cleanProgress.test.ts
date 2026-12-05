// The progress store: who listens hears every step, and nothing when nothing moved.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { createProgress } from "./cleanProgress";

describe("the progress of a clean-up", () => {
  it("tells its listeners of each step once, and keeps the same object while nothing moves", () => {
    const p = createProgress();
    const heard: number[] = [];
    const off = p.subscribe(() => heard.push(p.get().done));
    p.set({ done: 1, total: 9 });
    const at = p.get();
    p.set({ done: 1, total: 9 });
    expect(p.get()).toBe(at);
    p.set({ done: 2, total: 9 });
    p.reset();
    expect(p.get()).toEqual({ done: 0, total: 0 });
    off();
    p.set({ done: 3, total: 9 });
    expect(heard).toEqual([1, 2, 0]);
  });
});
