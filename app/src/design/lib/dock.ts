// The height of the notice docked above the player (NoticeBar.tsx), for what floats above it (the toasts). No React here.
let height = 0;
const listeners = new Set<() => void>();

export const dockHeight = {
  now: () => height,
  set(px: number) {
    if (px === height) return;
    height = px;
    for (const l of listeners) l();
  },
  subscribe(listener: () => void) {
    listeners.add(listener);
    return () => void listeners.delete(listener);
  },
};
