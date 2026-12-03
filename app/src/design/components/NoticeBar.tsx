// NoticeBar: something that goes on for a while and needs to be seen (a download that waits), docked in the shell between
// the main area and the player (Shell `notice`). It takes room of its own, so it covers no song and no control, and sheets,
// lists and menus lie over it as over the screen. A title, a line or two and a few buttons.
// A screen reader hears it once (`role="status"`, spoken again only when `say` changes), so a text that counts down
// is not read out every minute. Its buttons follow the toasts' press rules: no press within SETTLE_MS of their coming, a
// double click is one press, and the rest of a click sequence reaches nothing behind it.
import { useId, useLayoutEffect, useRef, useState } from "react";
import { cx } from "../lib/cx";
import { dockHeight } from "../lib/dock";
import { useFocusWhenGone } from "../lib/focusWhenGone";
import { Button, type ButtonVariant } from "./Button";
import { Icon } from "./Icon";
import { SETTLE_MS, shield } from "./Toast";

export interface NoticeAction {
  label: string;
  onClick: () => void;
  variant?: ButtonVariant;
}

export interface Notice {
  title: string;
  text: string;
  actions: readonly NoticeAction[];
  /** It is spoken when this changes (not whenever its text does). */
  say: string;
}

/** `notice` null: nothing to say. The spoken region stays, so that the next notice is heard. */
export function NoticeBar({ notice }: { notice: Notice | null }) {
  const [spoken, setSpoken] = useState({ say: "", text: "" });
  const say = notice?.say ?? "";
  if (say !== spoken.say) setSpoken({ say, text: notice ? `${notice.title}. ${notice.text}` : "" });
  return (
    <>
      <div className="visually-hidden" role="status">
        {spoken.text}
      </div>
      {notice && <Bar notice={notice} />}
    </>
  );
}

function Bar({ notice }: { notice: Notice }) {
  const titleId = useId();
  const box = useRef<HTMLElement>(null);
  const cameAt = useRef(0);
  useFocusWhenGone(box);
  const labels = notice.actions.map((a) => a.label).join(" ");
  useLayoutEffect(() => {
    cameAt.current = performance.now();
  }, [labels]);
  // Measured before the paint, so the toasts never lie on it for a frame. The slot, which may be lower than its content.
  useLayoutEffect(() => {
    const slot = box.current?.closest<HTMLElement>(".Shell-notice") ?? box.current;
    if (!slot) return;
    const measure = () => dockHeight.set(slot.offsetHeight);
    measure();
    const seen = new ResizeObserver(measure);
    seen.observe(slot);
    return () => {
      seen.disconnect();
      dockHeight.set(0);
    };
  }, []);
  return (
    <section ref={box} className="NoticeBar" aria-labelledby={titleId}>
      <Icon name="error" size={24} />
      <div className="NoticeBar-text">
        <span className="NoticeBar-title" id={titleId}>
          {notice.title}
        </span>
        <span className="NoticeBar-detail">{notice.text}</span>
      </div>
      <div className="NoticeBar-actions">
        {notice.actions.map((a) => (
          <Button
            key={a.label}
            small
            variant={a.variant}
            className={cx(a.variant === "link" && "NoticeBar-link")}
            onClick={(e) => {
              if (e.detail >= 2 || performance.now() - cameAt.current < SETTLE_MS) return;
              if (e.detail > 0 && box.current) shield(box.current.getBoundingClientRect());
              a.onClick();
            }}
          >
            {a.label}
          </Button>
        ))}
      </div>
    </section>
  );
}
