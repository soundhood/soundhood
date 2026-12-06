// The row of chips on top of Settings: one per group, always in view. A press goes to the group and puts the focus on
// its heading (so Tab goes on from there); the chip of the group in view is pressed. Opened for a group (`goTo`, its
// heading's words: the Settings action of a toast about the lookups), the sheet goes there as its chip would.
import { useEffect, useEffectEvent, useRef, useState, type RefObject } from "react";
import { Chip, ChipRow } from "../../design";

type Group = { id: string; title: string };

/** The groups in the sheet now: one can come and go (Developer). */
function groupsIn(box: HTMLElement): Group[] {
  return [...box.querySelectorAll<HTMLElement>(".SettingGroup > h3")].map((h) => ({ id: h.id, title: h.textContent ?? "" }));
}

export function SettingsNav({ box, goTo = "", onWent }: { box: RefObject<HTMLElement | null>; goTo?: string; onWent?: () => void }) {
  const [groups, setGroups] = useState<Group[]>([]);
  const [at, setAt] = useState("");
  const row = useRef<HTMLDivElement>(null);
  // The chip that was pressed stays the pressed one while its group cannot come up to the top (the last ones).
  const pressed = useRef("");

  useEffect(() => {
    const el = box.current;
    const body = el?.closest<HTMLElement>(".Sheet-body");
    if (!el || !body) return;
    const look = () => {
      const top = row.current?.getBoundingClientRect().bottom ?? 0;
      const heads = [...el.querySelectorAll<HTMLElement>(".SettingGroup > h3")];
      const passed = heads.filter((h) => h.getBoundingClientRect().top <= top + 24);
      const end = body.scrollTop > 0 && body.scrollTop + body.clientHeight >= body.scrollHeight - 2;
      const now = (passed[passed.length - 1] ?? heads[0])?.id ?? "";
      setAt(pressed.current && end ? pressed.current : now);
    };
    const read = () => {
      setGroups((g) => {
        const next = groupsIn(el);
        return JSON.stringify(next) === JSON.stringify(g) ? g : next;
      });
      look();
    };
    const byHand = () => (pressed.current = "");
    read();
    const watch = new MutationObserver(read);
    watch.observe(el, { childList: true });
    body.addEventListener("scroll", look, { passive: true });
    body.addEventListener("wheel", byHand, { passive: true });
    body.addEventListener("touchmove", byHand, { passive: true });
    return () => {
      watch.disconnect();
      body.removeEventListener("scroll", look);
      body.removeEventListener("wheel", byHand);
      body.removeEventListener("touchmove", byHand);
    };
  }, [box]);

  // On a narrow screen the row scrolls sideways: the pressed chip stays in view.
  useEffect(() => {
    const strip = row.current?.querySelector<HTMLElement>(".ChipRow");
    const chip = strip?.querySelector<HTMLElement>('[aria-pressed="true"]');
    if (!strip || !chip) return;
    const left = chip.offsetLeft - strip.offsetLeft;
    if (left < strip.scrollLeft || left + chip.offsetWidth > strip.scrollLeft + strip.clientWidth) strip.scrollLeft = left - (strip.clientWidth - chip.offsetWidth) / 2;
  }, [at, groups]);

  function go(id: string) {
    const head = document.getElementById(id);
    if (!head) return;
    pressed.current = id;
    head.parentElement?.scrollIntoView({ block: "start" });
    head.tabIndex = -1;
    head.focus({ preventScroll: true });
    setAt(id);
  }

  // Once the sheet has taken the focus and drawn its groups: the group asked for, then it is done.
  const goToGroup = useEffectEvent((title: string) => {
    const heads = box.current ? [...box.current.querySelectorAll<HTMLElement>(".SettingGroup > h3")] : [];
    const head = heads.find((h) => h.textContent === title);
    if (head) go(head.id);
    onWent?.();
  });
  useEffect(() => {
    if (!goTo) return;
    const frame = requestAnimationFrame(() => goToGroup(goTo));
    return () => cancelAnimationFrame(frame);
  }, [goTo]);

  return (
    <div className="SettingsNav" ref={row}>
      <ChipRow label="Go to">
        {groups.map((g) => (
          <Chip key={g.id} pressed={g.id === at} onClick={() => go(g.id)}>
            {g.title}
          </Chip>
        ))}
      </ChipRow>
    </div>
  );
}
