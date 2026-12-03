// Dropdown and MultiSelect: a button that shows the value and a chevron and opens a popover listbox
// of 36 px options; the chosen option has an aqua tick. Never a native <select>.
// ARIA: the button is a select-only combobox (aria-expanded, aria-controls, aria-activedescendant);
// the popover is a listbox of options with aria-selected. Focus stays on the button the whole time;
// once the list closes (a pick, Esc, its button) it stays there when the keyboard opened the list,
// and goes to where the layer under it starts when a pointer did (usePopoverFocus). Keys: Up and Down move (and open), Home and End, Enter or
// Space picks (a held key picks once: heldKeys.ts), Esc and Tab close, typed letters jump to the
// first option starting with them. MultiSelect keeps the popover open and toggles; its button reads "None", one
// name or "N chosen". With `searchLabel`, a MultiSelect of more than SEARCH_OVER options has a search field over
// them (listSearch.ts). Opening the list leaves the focus on the button, so no phone keyboard comes by itself; a
// letter typed there goes into the field, which then has the focus, and the arrows and Enter work in it too: Enter
// takes the entry an arrow or the typed text came to, nothing before that, and on a touch screen, without an arrow, it
// only puts the keyboard away. The open list is a layer (usePopoverLayer): nothing behind it hears the keys
// heard on the window, Esc closes it first, and a sheet that opens closes it. It is drawn in the
// shell's overlay layer against its button (usePopoverPlacement), so a sheet body or pane that
// scrolls never clips it: every option can be scrolled to, seen and picked.
import { useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { createPortal, flushSync } from "react-dom";
import { cx, cssVars } from "../lib/cx";
import { foundIn } from "../lib/listSearch";
import { useOverlayLayer } from "../lib/overlayLayer";
import { isPrintable, useOutsidePress, usePopoverFocus, usePopoverLayer, usePopoverPlacement, useTypeahead } from "../lib/usePopover";
import { Icon } from "./Icon";
import { IconButton } from "./IconButton";

/** A list with a search field shows it when it has more options than this. */
export const SEARCH_OVER = 8;

export interface DropdownOption<V extends string = string> {
  value: V;
  label: string;
  /** A short fact at the option's end ("12 songs"). */
  meta?: string;
  /** Other names the search field finds it by. */
  otherNames?: readonly string[];
  disabled?: boolean;
}

interface ListboxProps {
  /** Name of the control, for assistive tech (the settings row label). */
  label: string;
  labels: readonly string[];
  metaAt: (i: number) => string | undefined;
  otherNamesAt?: (i: number) => readonly string[] | undefined;
  disabledAt: (i: number) => boolean;
  selectedAt: (i: number) => boolean;
  firstSelected: number;
  multi: boolean;
  text: string;
  searchLabel?: string;
  pick: (i: number) => void;
  defaultOpen?: boolean;
  disabled?: boolean;
  className?: string;
}

function Listbox({
  label,
  labels,
  metaAt,
  otherNamesAt,
  disabledAt,
  selectedAt,
  firstSelected,
  multi,
  text,
  searchLabel,
  pick,
  defaultOpen,
  disabled,
  className,
}: ListboxProps) {
  const id = useId();
  const listId = `${id}-list`;
  const optionId = (i: number) => `${id}-opt-${i}`;
  const root = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const popover = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLInputElement>(null);
  // An arrow came to the active option (no phone keyboard has them).
  const arrowed = useRef(false);
  const [open, setOpen] = useState(!!defaultOpen);
  const [active, setActive] = useState(defaultOpen ? Math.max(0, firstSelected) : -1);
  // Decided as the list opens, so the field never goes while someone types in it.
  const searchable = !!searchLabel && labels.length > SEARCH_OVER;
  const [searching, setSearching] = useState(!!defaultOpen && searchable);
  const [typed, setTyped] = useState("");
  const [width, setWidth] = useState(0);
  const typeahead = useTypeahead(labels);
  const layer = useOverlayLayer();
  // The options shown, by their place in `labels`; `active` is a place among them.
  const found = searching ? foundIn(labels, typed, otherNamesAt) : labels.map((_, i) => i);
  const last = found.length - 1;
  const at = Math.min(active, last);

  const show = (i: number) => {
    setOpen(true);
    setSearching(searchable);
    setTyped("");
    setWidth(0);
    setActive(Math.min(Math.max(0, i), labels.length - 1));
  };
  /** What is typed in the field, and the first option it leaves; in an empty field no option is chosen yet. */
  const search = (words: string) => {
    arrowed.current = false;
    setTyped(words);
    setActive(words.trim() ? 0 : -1);
  };
  // `refocus`: the focus goes back by the one rule (usePopoverFocus): to the button when the
  // keyboard opened the list, else where the layer under it starts (Space never opens it again).
  const focusBack = usePopoverFocus(open, () => button.current);
  const close = (refocus = false) => {
    // The field goes with the list: the focus must not go to the page.
    if (popover.current?.contains(document.activeElement)) button.current?.focus({ preventScroll: true });
    setOpen(false);
    if (refocus) focusBack();
  };
  const choose = (i: number | undefined) => {
    if (i === undefined || i < 0 || disabledAt(i)) return;
    pick(i);
    if (!multi) close(true);
  };

  // In the shell's overlay layer; in place outside a shell (a fixture page).
  const place = (drawn: ReactNode) => (layer ? createPortal(drawn, layer) : drawn);

  usePopoverLayer(open, popover, () => button.current, close);
  useOutsidePress(open, [root, popover], () => close());
  usePopoverPlacement(open, root, popover, { onLost: () => close(), searched: searching });
  // Keep the active option in view inside the popover (never scrolls the page).
  useLayoutEffect(() => {
    // Without a field the popover is the list itself.
    const p = searching ? list.current : popover.current;
    const o = p?.children[at] as HTMLElement | undefined;
    if (!open || !p || !o) return;
    if (o.offsetTop < p.scrollTop) p.scrollTop = o.offsetTop;
    else if (o.offsetTop + o.offsetHeight > p.scrollTop + p.clientHeight) {
      p.scrollTop = o.offsetTop + o.offsetHeight - p.clientHeight;
    }
  }, [open, at, typed, searching]);
  // A list that is searched keeps the width it opened with.
  useLayoutEffect(() => {
    if (open && searching) setWidth(popover.current?.offsetWidth ?? 0);
  }, [open, searching]);

  /** The keys of the open list, in the field and on the button. True for one it took. */
  const listKey = (k: string): boolean => {
    if (k === "Enter") {
      choose(found[at]);
      return true;
    }
    if (k === "ArrowDown") setActive(Math.min(last, at + 1));
    else if (k === "ArrowUp") setActive(Math.max(0, at - 1));
    else if (k === "PageUp") setActive(0);
    else if (k === "PageDown") setActive(last);
    else return false;
    arrowed.current = true;
    return true;
  };

  const onFieldKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.nativeEvent.isComposing) return;
    // Esc: the layer closes the list. Tab goes on from the button, where the field belongs.
    if (e.key === "Tab") close();
    else if (e.key === "Enter" && !arrowed.current && matchMedia("(pointer: coarse)").matches) {
      // The phone keyboard's "Done": it goes away, and the list takes its focus.
      e.preventDefault();
      list.current?.focus({ preventScroll: true });
    } else if (listKey(e.key)) e.preventDefault();
  };

  const onKeyDown = (e: KeyboardEvent<HTMLButtonElement>) => {
    const k = e.key;
    if (!open) {
      if (k === "ArrowDown" || k === "Enter" || k === " ") show(firstSelected);
      else if (k === "ArrowUp") show(firstSelected >= 0 ? firstSelected : labels.length - 1);
      else if (isPrintable(e) && searchable) {
        // Opens it with the letter in the field: the key itself types there.
        flushSync(() => show(firstSelected));
        field.current?.focus({ preventScroll: true });
        return;
      } else if (isPrintable(e)) {
        const i = typeahead(k, firstSelected, e.timeStamp);
        show(i >= 0 ? i : firstSelected);
      } else return;
      e.preventDefault();
      return;
    }
    if (k === "Home") setActive(0);
    else if (k === "End") setActive(last);
    else if (k === " ") choose(found[at]);
    // Esc: the layer closes the list before any handler hears the key (usePopoverLayer).
    else if (k === "Tab") {
      close();
      return;
    } else if (listKey(k)) {
      // Done.
    } else if (searching && (isPrintable(e) || k === "Backspace")) {
      // Into the field: the key itself types there.
      field.current?.focus({ preventScroll: true });
      return;
    } else if (isPrintable(e)) {
      const i = typeahead(k, active, e.timeStamp);
      if (i >= 0) setActive(i);
    } else return;
    e.preventDefault();
  };

  const listProps = { id: listId, role: "listbox", "aria-label": label, "aria-multiselectable": multi || undefined } as const;
  const options = found.map((i, n) => (
    <div
      key={i}
      id={optionId(i)}
      role="option"
      aria-label={metaAt(i) ? `${labels[i]}, ${metaAt(i)}` : undefined}
      aria-selected={selectedAt(i)}
      aria-disabled={disabledAt(i) || undefined}
      className={cx("Option", n === at && "is-active")}
      onMouseMove={() => at !== n && setActive(n)}
      onClick={() => choose(i)}
    >
      <Icon name="check" size={18} />
      <span className="Option-label">{labels[i]}</span>
      {metaAt(i) && <span className="Option-meta">{metaAt(i)}</span>}
    </div>
  ));

  return (
    <div className={cx("Dropdown", className)} ref={root}>
      <button
        ref={button}
        type="button"
        className="Dropdown-button"
        role="combobox"
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={listId}
        aria-activedescendant={open && at >= 0 ? optionId(found[at]) : undefined}
        aria-label={label}
        disabled={disabled}
        onClick={() => (open ? close(true) : show(firstSelected))}
        onKeyDown={onKeyDown}
      >
        <span className="Dropdown-value">{text}</span>
        <Icon name="chevronDown" size={16} />
      </button>
      {open &&
        place(
          <div
            ref={popover}
            className={cx("Popover", searching && "has-search")}
            style={searching && width ? cssVars({ "--list-w": `${width}px` }) : undefined}
            // Keep the focus where it is (the button, the field) while the pointer picks.
            onMouseDown={(e) => {
              if (e.target !== field.current) e.preventDefault();
            }}
            {...(searching ? {} : listProps)}
          >
            {searching ? (
              <>
                <div className="SearchField Popover-search">
                  <Icon name="search" size={20} />
                  <input
                    ref={field}
                    type="text"
                    // Its own width must not widen the list.
                    size={1}
                    role="combobox"
                    inputMode="search"
                    enterKeyHint="done"
                    autoComplete="off"
                    spellCheck={false}
                    value={typed}
                    placeholder={searchLabel}
                    aria-label={searchLabel}
                    aria-autocomplete="list"
                    aria-expanded
                    aria-controls={listId}
                    aria-activedescendant={at >= 0 ? optionId(found[at]) : undefined}
                    onFocus={() => typed || setActive(-1)}
                    onChange={(e) => search(e.currentTarget.value)}
                    onKeyDown={onFieldKeyDown}
                  />
                  {typed && <IconButton icon="close" size={18} label="Clear search" tabIndex={-1} onClick={() => search("")} />}
                </div>
                <div ref={list} className="Popover-list" tabIndex={-1} {...listProps}>
                  {options}
                </div>
                {found.length === 0 && <p className="Popover-none">Nothing matches</p>}
                <span className="visually-hidden" role="status">
                  {typed.trim() ? `${found.length} of ${labels.length} match` : ""}
                </span>
              </>
            ) : (
              options
            )}
          </div>,
        )}
    </div>
  );
}

export interface DropdownProps<V extends string> {
  label: string;
  options: readonly DropdownOption<V>[];
  value: V;
  onChange: (value: V) => void;
  /** Open on first render (fixture pages). */
  defaultOpen?: boolean;
  disabled?: boolean;
  className?: string;
}

export function Dropdown<V extends string>({ options, value, onChange, ...rest }: DropdownProps<V>) {
  const selected = options.findIndex((o) => o.value === value);
  return (
    <Listbox
      {...rest}
      labels={options.map((o) => o.label)}
      metaAt={(i) => options[i].meta}
      disabledAt={(i) => !!options[i].disabled}
      selectedAt={(i) => i === selected}
      firstSelected={selected}
      multi={false}
      text={selected >= 0 ? options[selected].label : ""}
      pick={(i) => onChange(options[i].value)}
    />
  );
}

export interface MultiSelectProps<V extends string> {
  label: string;
  options: readonly DropdownOption<V>[];
  values: readonly V[];
  onChange: (values: V[]) => void;
  /** Button text with nothing chosen. */
  noneLabel?: string;
  /** Names the search field a list of more than SEARCH_OVER options gets ("Search genres"); without it, none. */
  searchLabel?: string;
  defaultOpen?: boolean;
  disabled?: boolean;
  className?: string;
}

export function MultiSelect<V extends string>({
  options,
  values,
  onChange,
  noneLabel = "None",
  ...rest
}: MultiSelectProps<V>) {
  const chosen = options.filter((o) => values.includes(o.value));
  const text = chosen.length === 0 ? noneLabel : chosen.length === 1 ? chosen[0].label : `${chosen.length} chosen`;
  return (
    <Listbox
      {...rest}
      labels={options.map((o) => o.label)}
      metaAt={(i) => options[i].meta}
      otherNamesAt={(i) => options[i].otherNames}
      disabledAt={(i) => !!options[i].disabled}
      selectedAt={(i) => values.includes(options[i].value)}
      firstSelected={options.findIndex((o) => values.includes(o.value))}
      multi
      text={text}
      pick={(i) => {
        const v = options[i].value;
        onChange(values.includes(v) ? values.filter((x) => x !== v) : [...values, v]);
      }}
    />
  );
}
