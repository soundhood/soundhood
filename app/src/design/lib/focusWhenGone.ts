// What goes away with the focus in it (a toast, the docked notice) hands it on: to the sheet or setup on top, else to
// where the screen starts, never to the page.
import { useLayoutEffect, type RefObject } from "react";
import { focusMainArea } from "./dom";
import { refocusTopLayer } from "./layers";

/** The clean-up runs before the element leaves the page, so the focus is still inside then. */
export function useFocusWhenGone(box: RefObject<HTMLElement | null>) {
  useLayoutEffect(() => {
    const el = box.current;
    return () => {
      if (!el?.contains(document.activeElement)) return;
      queueMicrotask(() => {
        // Still in the page: not gone (React's StrictMode runs an effect's cleanup once at mount).
        if (el.isConnected) return;
        const now = document.activeElement;
        if (now && now !== document.body) return;
        if (!refocusTopLayer()) focusMainArea();
      });
    };
  }, [box]);
}
