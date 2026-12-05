// Back: Android's swipe from the edge (or its Back button). It takes one step at a time: what is on
// top closes first (a list or menu, a sheet), then what the screen itself opened (the lyrics, Playing,
// Select mode: useBackStep), then the page before comes back (useNavigation). With nothing left the
// app leaves the screen and goes on in the background, so the music plays on. Android closes its own
// keyboard before any of it. Nothing happens on the PC.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { onBackButtonPress } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { closeTopLayer } from "../design/lib/layers";
import { createSheetStack } from "../design/lib/sheetStack";

type Step = { back: () => void };
const steps = createSheetStack<Step>();

/** While `active`, Back does this before it leaves the page; the newest one first. */
export function useBackStep(active: boolean, back: () => void) {
  const latest = useRef(back);
  useLayoutEffect(() => {
    latest.current = back;
  });
  const [self] = useState<Step>(() => ({ back: () => latest.current() }));
  useEffect(() => {
    if (!active) return;
    steps.open(self);
    return () => steps.close(self);
  }, [active, self]);
}

/** One step back; false when there is none. `goBack` is the page before (useNavigation). */
function stepBack(goBack: () => boolean): boolean {
  const layer = closeTopLayer();
  // The first-launch setup: nothing lies behind it.
  if (layer !== "none") return layer === "closed";
  const step = steps.top();
  if (!step) return goBack();
  step.back();
  return true;
}

export function useBack(isMobile: boolean, goBack: () => boolean) {
  const latest = useRef(goBack);
  useLayoutEffect(() => {
    latest.current = goBack;
  });
  useEffect(() => {
    if (!isMobile) return;
    let active = true;
    let un: (() => void) | null = null;
    onBackButtonPress(() => {
      if (!stepBack(() => latest.current())) void invoke("plugin:soundhood-ytdl|leave_app").catch(() => {});
    })
      .then((l) => {
        if (active) un = () => void l.unregister();
        else void l.unregister();
      })
      .catch(() => {}); // Android's own Back then: it leaves the app
    return () => {
      active = false;
      un?.();
    };
  }, [isMobile]);
}
