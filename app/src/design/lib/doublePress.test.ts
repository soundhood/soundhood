// Which press is the second of a double one (doublePress.ts): the system counts a mouse, the row and the
// time decide on touch.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { createDoublePress, DOUBLE_TAP_MS, pressInfo } from "./doublePress";

const tap = (timeStamp: number) => ({ detail: 1, timeStamp, pointerType: "touch" });
const click = (timeStamp: number, detail: number) => ({ detail, timeStamp, pointerType: "mouse" });

describe("two presses of one row", () => {
  it("a mouse: the system counts the clicks, not the time", () => {
    const p = createDoublePress();
    expect(p.press("a", click(0, 1))).toBe(false);
    expect(p.press("a", click(800, 2))).toBe(true);
    // Two clicks the system did not count as a double one, however close.
    expect(p.press("b", click(1000, 1))).toBe(false);
    expect(p.press("b", click(1010, 1))).toBe(false);
  });

  it("a mouse: a second click on another row is a first press there", () => {
    const p = createDoublePress();
    expect(p.press("a", click(0, 1))).toBe(false);
    expect(p.press("b", click(100, 2))).toBe(false);
  });

  it("a third click is no second double click", () => {
    const p = createDoublePress();
    p.press("a", click(0, 1));
    expect(p.press("a", click(100, 2))).toBe(true);
    expect(p.press("a", click(200, 3))).toBe(false);
  });

  it("touch: the row and the time decide, whatever detail says", () => {
    const p = createDoublePress();
    expect(p.press("a", tap(0))).toBe(false);
    expect(p.press("a", tap(DOUBLE_TAP_MS))).toBe(true);
    expect(p.press("a", tap(1000))).toBe(false);
    expect(p.press("a", tap(1001 + DOUBLE_TAP_MS))).toBe(false);
    expect(p.press("a", { ...tap(5000), detail: 2 }), "a slow tap the WebView counted").toBe(false);
  });

  it("touch: two fast taps on two rows, then one back, are three single taps", () => {
    const p = createDoublePress();
    expect(p.press("a", tap(0))).toBe(false);
    expect(p.press("b", tap(100))).toBe(false);
    expect(p.press("a", tap(200))).toBe(false);
  });

  it("a tap and then a click are not a pair", () => {
    const p = createDoublePress();
    p.press("a", tap(0));
    expect(p.press("a", click(100, 2))).toBe(false);
  });

  it("a click of no pointer (a screen reader) is always a single press", () => {
    const p = createDoublePress();
    const spoken = (timeStamp: number) => ({ detail: 0, timeStamp });
    expect(p.press("a", spoken(0))).toBe(false);
    expect(p.press("a", spoken(50))).toBe(false);
  });

  it("reset forgets the first press", () => {
    const p = createDoublePress();
    p.press("a", tap(0));
    p.reset();
    expect(p.press("a", tap(100))).toBe(false);
  });

  it("reads a click event, React's or the window's own", () => {
    const native = { detail: 2, timeStamp: 7, pointerType: "touch" };
    expect(pressInfo(native)).toEqual(native);
    expect(pressInfo({ detail: 2, timeStamp: 7, nativeEvent: native as unknown as Event })).toEqual(native);
    expect(pressInfo({ detail: 0, timeStamp: 7, nativeEvent: { pointerType: "" } as unknown as Event }).pointerType).toBeUndefined();
  });
});
