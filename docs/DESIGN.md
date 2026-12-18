# Design system

How Soundhood looks and behaves, on every screen size, in one place. The values live in
[`app/src/design/tokens.css`](../app/src/design/tokens.css), the only file allowed to hold raw colours;
this document says where each one is used and specifies every component. Screens: [SCREENS](SCREENS.md).
Keyboard: [SHORTCUTS](SHORTCUTS.md). Why things are the way they are: [DECISIONS](DECISIONS.md).

## Principles

- **One product on every device.** One component tree, one token set, one icon set. The PC and the
  phone differ only by the size of the window (container queries on the app shell) and by the kind of
  pointer (`pointer: coarse` raises hit targets and shows actions that a mouse reveals on hover).
  Nothing in the UI asks which platform it runs on to decide a layout.
- **Quiet, then one accent.** Near-black surfaces, light grey text, and aqua used sparingly for what is
  playing or active. A screen never competes with itself ("component soup"): one primary action, the
  rest as icons or text buttons.
- **The music is the colour.** Artwork is the only colourful thing on a screen. A dark tint taken from
  the playing cover appears on player surfaces only.
- **Plain words.** Labels say what happens ("Undo", "Copy log", "Save as playlist"). No shortcut
  legends on screen; shortcuts are documented in [SHORTCUTS](SHORTCUTS.md).

## Hard rules

These come from the build brief and are checked by lints or reviewers. Breaking one fails the build.

| Rule | Checked by |
|---|---|
| Raw colour values only in `tokens.css` | `tools/token-lint.mjs` |
| No blue in UI chrome (hue 200 to 250 degrees, saturation above 0.5, at most 0.1 % of pixels; artwork and its tint exempt) | `tools/blue-scan.mjs` on the visual suite |
| No white surfaces or margins; white only as `--fg-0` text | design reviewer |
| SVG icons only; no emoji or symbol characters as icons (U+1F000 to U+1FAFF, U+2600 to U+27BF, U+2B00 to U+2BFF in TSX) | `tools/token-lint.mjs` |
| No native scrollbars, `<select>`, range, checkbox or radio look | `tools/token-lint.mjs` (`appearance`), `tools/screenshot/scrollbars.spec.mjs`, design reviewer |
| No shortcut legends on screen; no J/K shortcuts; a tap or click chooses a song, a double one plays it | design reviewer |
| Text contrast 4.5:1 or better, UI boundaries 3:1 or better | `tools/contrast-lint.mjs` |
| At most one aqua-filled element per screen (plus hairlines and markers) | design reviewer |
| Purple never carries text or meaning alone | `tools/contrast-lint.mjs`, design reviewer |

## Colour

| Token | Value | Used for |
|---|---|---|
| `--bg-0` | `#0f0f0f` | the canvas: screens, the tab bar, the sidebar |
| `--bg-1` | `#212121` | sheets, cards, the mini player, the player bar, search fields |
| `--bg-2` | `#2a2a2a` | inputs, buttons, chips, popovers, hover on a card |
| `--bg-3` | `#333333` | pressed and selected: a selected chip, an active option, a toast |
| `--line` / `--line-strong` | white at 8 % / 14 % | 1 px separators and outlines; elevation is a surface step plus a line, never a shadow |
| `--fg-0` | `#ededed` | primary text and icons in their strong state |
| `--fg-1` | `#a3a3a3` | secondary text (artist, counts, help lines), resting icons |
| `--fg-2` | `#707070` | non-text only (drag handles, the sheet grabber): it measures 3.8:1 on `--bg-0`, below the text floor |
| `--fg-disabled` | `#4d4d4d` | disabled controls and missing files |
| `--aqua` | `#00ffbf` | the single primary: what plays (title, 3 px bar, equaliser), the active tab, the progress hairline, the focus ring, the one filled button |
| `--aqua-ink` | `#0f0f0f` | glyphs and text on aqua and on danger |
| `--aqua-dim` | aqua at 18 % | the selected-row wash, text selection |
| `--purple` | `#8c19ff` | non-text fill only: the slider's filled part, a switch that is on, badge backgrounds under light text |
| `--lilac` | `#c9a3ff` | purple-family text (outline badges), the slider knob, the switch knob when on |
| `--danger` | `#ff5c7a` | destructive buttons, error rows |
| `--warn` | `#ffb454` | warnings (a VPN is on, a helper is old) |
| `--ok` | aqua | done states |

**Aqua rationing.** Per screen: one aqua-filled element at most (the play button of the full player, or
of the player bar when the full player is not open, or a primary button in a sheet), plus markers:
the playing row, the active tab or nav item, the hairline, focus rings, a ticked checkbox, text actions
in toasts and empty states. Selected chips step up to `--bg-3` instead of turning aqua.

**Artwork tint.** A worker reduces the cover to 32 x 32, finds four colours with k-means, picks the
dominant one and clamps it in OKLCH: lightness 0.18 to 0.32, chroma at most 0.08, and at most 0.04 when
the hue is within 25 degrees of aqua (about 165) or purple (about 290), so the tint never reads as a
brand colour. The result is cached by the cover's hash and set as `--tint` on the shell. It appears in
three places only: the full player's background gradient, the top 40 % of the right pane, and a soft
glow behind the mini player's and the player bar's artwork. It changes over `--dur-xl`. Never on bars,
tabs, text, sliders or buttons.

**More contrast.** Under `prefers-contrast: more`, `--fg-1` lifts to `#c0c0c0` and the lines to 24 %
and 32 %.

## Type

Inter 4.1 (variable, with its optical-size axis), bundled in `app/src/design/fonts/` with its licence;
never loaded from a network. The About group in Settings credits it under the SIL Open Font License.

| Role | Token | Size / line, weight | Used for |
|---|---|---|---|
| display | `--t-display` | 40/44, 700, tracking -0.02em | desktop screen titles, the desktop full player's title |
| h1 | `--t-h1` | 28/34, 700, -0.02em | phone screen titles |
| h2 | `--t-h2` | 22/28, 600 | sheet titles, the phone full player's title (two lines at most), empty states |
| h3 | `--t-h3` | 17/22, 600 | section headers, the queue title, the wordmark |
| body | `--t-body` | 15/20, 450 on the phone; 14/20 on the desktop shell | rows, labels |
| body-strong | `--t-body-strong` | 15/20 (14/20), 550 | names in cards, the mini player's title, buttons |
| body-sm | `--t-body-sm` | 13/18, 400 | artists, counts, help lines |
| caption | `--t-caption` | 12/16, 500 | tab labels, times, small figures |
| overline | `--t-overline` | 11/14, 600, uppercase, tracking 0.06em | group headings, "Playing from" |

Times and counts use `font-variant-numeric: tabular-nums`. Nothing is smaller than 11 px. Rows keep
one line with an ellipsis; only the full player's title wraps to two lines.

The sizes above are at the default text size. Every type token multiplies by `--text-scale`, set on
the root element only: 1, 1.15 or 1.3 (Settings, Appearance, Text size; [DECISIONS](DECISIONS.md)).

## Space and size

A 4-point scale, `--sp-1` to `--sp-12` = 4, 8, 12, 16, 20, 24, 32, 40, 48, 64, 80, 96 px. Radii
`--r-xs` 4 (thumbs), `--r-sm` 8 (inputs, nav items), `--r-md` 12 (mosaics, search fields, popovers,
toasts), `--r-lg` 16, `--r-xl` 24 (sheets, the full player's artwork), `--r-pill` (buttons, chips).

| Size | Phone | Tablet | Desktop |
|---|---|---|---|
| side gutter `--gutter` | 16 | 24 | 32 |
| row `--row-h` (at 100 % text) | 56 | 56 | 48 |
| thumbs | 40 in rows, 48 and 56 in bars | same | same |
| bottom block | mini player 56 + tab bar 56 + inset | player bar 72 | player bar 80 |
| sidebar | none | 72 rail | 240 (200 to 320, collapsible to the rail) |
| right pane | none | none | 320 (optional, remembered; hidden when the window is under 600 px tall) |
| hit target `--hit` | 44 (touch) | 44 or 32 | 32 (mouse), with 8 px between targets |
| icons | 20, 24, 32 | same | same |

Rows grow with the text: `--row-h` adds 38 px (the two text lines a row holds) for every 100 % of
`--text-scale` above 1, so it stays 56 and 48 px at 100 % and is about 67 and 59 px at 130 %. The
VirtualList reads the computed height, so long lists keep their fixed-height rows at every text size.

Shadows only on what floats: popovers and toasts (`--shadow-float`); the full player's artwork has
`--shadow-art`. Overlays are `--bg-1` over a backdrop of black at 60 % with a 16 px blur, a solid
backdrop where `backdrop-filter` is missing (WebKitGTK).

## Motion

Durations `--dur-xs` 100, `--dur-s` 150, `--dur-m` 250, `--dur-l` 400, `--dur-xl` 500 ms. Easings
`--ease-standard`, `--ease-decel` (things arriving), `--ease-accel` (leaving), `--ease-emph` (sheets,
the tab indicator). Only transform, opacity and colour animate; never height or position offsets.

| Moment | Motion |
|---|---|
| row and button press | scale to 0.97 (buttons) or a press wash (rows), `--dur-xs` |
| play and pause | the glyph swaps with a 150 ms cross-fade |
| tab change | the aqua indicator slides, `--dur-m`, `--ease-emph` |
| mini player to full player | the full player rises from the bottom (`--dur-l`, `--ease-emph`), the artwork grows from the mini player's thumb (shared element where the WebView supports view transitions, else the rise alone) |
| sheets | rise from the bottom on the phone; fade and lift 8 px in the middle on wider shells |
| toasts | fade and lift 8 px |
| artwork tint | colour change over `--dur-xl` |
| progress hairline | `transform: scaleX()` driven by `requestAnimationFrame`, no CSS transition |
| Lyrics button looking up lyrics | its icon pulses in opacity, 1.4 s each way, until the answer comes |
| lists | virtualised; rows never animate in |

`linear()` spring easings are an enhancement only. Under `prefers-reduced-motion: reduce` every
duration is zero except opacity fades, which stay at 120 ms or less (`--dur-opacity`); the equaliser
and the Lyrics button looking up lyrics stand still.

## Layout

The shell is a size container (`container: shell / size`). Its width alone picks the layout:

| Shell width | Layout |
|---|---|
| under 720 px | **phone**: one screen at a time; a screen header with the title, actions and the search field; the mini player and four bottom tabs; sheets from the bottom; the full player fills the screen above the tabs |
| 720 to 1079 px | **tablet**: a 72 px rail of icons on the left, a 72 px player bar replaces the mini player and the tabs; sheets open in the middle |
| 1080 px and wider | **desktop**: sidebar (wordmark, search field, four nav items, the playlists), main, an optional 320 px right pane holding the queue, an 80 px player bar |
| 1440 px and wider | the main content is at most 1200 px wide, centred; the full player takes the whole main area |
| under 600 px tall (desktop) | the right pane hides |

The same screens fill the main area at every size: Playlists, Artists, Folders, a list of tracks,
Playing, Search. Visibility helpers `.is-wide-only` and `.is-narrow-only` switch an element by shell
width, never by platform. Features that exist only on one platform (Proton Drive runs inside the phone
app; on the PC the Proton Drive app mirrors the library) show or hide by what the host reports, and
that is listed as such in [SCREENS](SCREENS.md).

Insets: on Android `MainActivity` pads the web view by the system bars and the display cutout itself
(native padding, on the canvas colour), so the CSS inset variables (`--inset-top`, ...) stay 0 there
([DECISIONS](DECISIONS.md), 2026-11-10); `env(safe-area-inset-*)` is not used (unreliable).

Scrollbars: an 8 px bar with a `--scrollbar` thumb (2 px clear of its edges) on a transparent track,
no arrow buttons, on every scrolling box with a mouse; none on touch (`pointer: coarse`). Chromium
and WebKitGTK draw it from the `::-webkit-scrollbar` rules in `base.css`; `scrollbar-width` and
`scrollbar-color` are set only where those are unsupported (since Chromium 121 either one turns them
off, and Windows draws its own wider bar with arrows). `scrollbars.spec.mjs` shows and checks it.

Start: the window and the page are the canvas colour before the UI paints, never white: the main
window's `backgroundColor` in `tauri.conf.json`, an inline `html, body` background in `index.html`,
and on Android the theme's `windowBackground` (day and night; `scripts/patch-android.py`).

## Icons

One set drawn for Soundhood in [`app/src/design/icons/icons.ts`](../app/src/design/icons/icons.ts): a
24 x 24 grid, 1.5 px round strokes inside a 2 px margin; transport glyphs and dots are solid. Drawn by
`<Icon name="..." size={20|24|32} />`; another size is allowed for a special case (18 in menus, 48 in
empty states and the first-launch steps). An icon that is the only content of a button needs an
`aria-label` on the button. The names in the brief (the gear, the bolt, the three dots) are names only:
they render as `settings`, `smart` and `more` from the set.

| Group | Icons |
|---|---|
| brand | `mark` |
| transport | `play`, `pause`, `prev`, `next`, `shuffle`, `repeat`, `repeatOne` |
| player | `queue`, `lyrics`, `playlistAdd`, `playlistRemove`, `more`, `volume`, `volumeMute`, `equalizer`, `expand` |
| navigation | `playlists`, `artists`, `folders`, `playing`, `search`, `settings`, `sidebar`, `back`, `chevronLeft`, `chevronRight`, `chevronDown`, `chevronUp`, `close` |
| actions | `plus`, `check`, `edit`, `trash`, `download`, `link`, `paste`, `copy`, `undo`, `sync`, `sort`, `select`, `drag`, `smart`, `filter`, `log`, `globe`, `music` |
| states | `info`, `warning`, `error`, `done` |

## App icon

The mark: a hood (an arch) over three equaliser bars, the same three bars that mark the playing song in
every list. Sources in [`app/src/design/brand/`](../app/src/design/brand/):

- `app-icon.svg`: aqua mark on `#0f0f0f`, rounded square; the PC, the installer and the launcher.
- `app-icon-foreground.svg`: the aqua mark inside the 66/108 safe zone for Android's adaptive icon,
  over a `#0f0f0f` background layer.
- `app-icon-mono.svg`: white mark on transparent; the tray, the Android notification, Android Auto
  and Android's themed icon.
- `app/public/favicon.svg`: a copy of `app-icon.svg`, the web UI's favicon.

The platform files in `app/src-tauri/icons/` and the Android resources are generated from these with
`tauri icon` ([DEV](DEV.md)); never hand-edit the generated files.

## Components

Every component is implemented once in `app/src/design/components/` and used on every screen size.
Each has a fixture page (`app/fixtures.html#<Component>`, sources in `app/src/design/fixtures/`),
photographed by the screenshot harness at the four viewports, and at 390 x 844 and 1280 x 800 in the
three modes ([TESTING](TESTING.md#visual-suite)). Sizes below are for the phone unless a desktop size
is given. ARIA roles and keys are part of the spec.

### Primitives

**Icon.** An inline SVG from the set. Decorative (`aria-hidden`) by default; given a `title` it
becomes an image named by it (`role="img"`), for an icon that carries meaning with no text beside
it, such as a BatchReport row's status. Each icon's markup is built once and reused, so a re-render
never replaces its paths in the middle of a press (that once swallowed clicks).

**IconButton.** A round hit target (`--hit`) around a 20 or 24 px icon. Resting `--fg-1`, hover
`--fg-0` with a 4 % wash, press scale 0.92, `is-on` aqua (shuffle or repeat on, the queue pane open).
`aria-label` is required; `aria-pressed` for toggles. Like every control, a held key is one press
(Accessibility, below).

**Button.** A 40 px pill (32 px `is-small`). Variants: default (`--bg-2`), `is-primary` (aqua fill,
ink text; counts as the screen's one aqua fill), `is-danger` (danger fill, ink text), `is-text`
(transparent), `is-link` (aqua text, for one action in an empty state or a toast). Disabled: `--bg-2`
with `--fg-disabled` text.

**PlayButton.** The round aqua play/pause: 64 px in the full player, 40 px in the player bar. Its
glyph cross-fades between play and pause.

**Switch.** A 32 x 18 track: off `--bg-3` with a 1 px edge and a `--fg-1` knob; on `--purple` with a
1 px `--lilac` edge and a `--lilac` knob (purple alone is 2.8:1 on a sheet, the edge makes the
boundary 3:1, checked by `tools/contrast-lint.mjs`). `role="switch"`, `aria-checked`, Space and Enter toggle. The whole settings row is the
click target.

**Checkbox.** A 20 px rounded square used in Select mode: off a `--fg-1` outline, on aqua with an ink
check. `role="checkbox"`, `aria-checked`.

**Slider.** A native range input drawn from scratch (`appearance: none`): a 3 px track in `--bg-3`
with a 1 px inner edge (`--track-edge`) for 3:1 boundary contrast, the filled part in `--purple` up to
`--percent`, a 12 px `--lilac` knob (16 px on touch) that grows to 1.25x while dragged. Times beside
it in caption tabular figures. Arrow keys step 5 s (position) or 5 % (volume); Home and End.

**BandSlider.** One of the equalizer's ten upright sliders, side by side without a gap, so a column is as wide a target as there
is room for and 120 to 176 px high. Its value over it (caption, `--fg-0`), its name under it (`--fg-1`), a 3 px track as the
Slider's, a 1 px line at zero, the part from zero to the knob in `--purple`, a 16 px `--lilac` knob. Whole steps. The mouse goes
to where it is pressed, or takes the knob as it is; a finger moves the knob by as far as it moves, a tap goes there; a double
press goes to zero unless its second half is a drag; the wheel acts only on the slider that has the focus. A drag never scrolls, never closes the sheet, never
reaches a neighbour. `role="slider"`, upright; arrows 1, Page Up and Page Down 3, Home and End, 0 for zero; read out as "62
hertz, plus 4 decibels". Off: no fill, the knob in `--fg-disabled`, out of the tab order.

**EqualizerButton.** The player's IconButton for the equalizer: it opens the sheet, so it is no toggle; while the equalizer is
on the icon is aqua (a marker, as Shuffle's) and its name is "Equalizer, on".

**Chip.** A 32 px pill under a search field: resting outline `--line-strong` with `--fg-1` text;
pressed `--bg-3` with `--fg-0`. `aria-pressed`. A row of chips scrolls sideways without a scrollbar.

**Badge.** An 18 px pill: purple fill with light text (the smart-playlist bolt), or `is-outline` lilac
text (Generated lyrics).

**SearchField.** A 40 px field on `--bg-1` with a search icon and, while it has text, a clear
button. Esc clears it; empty, it closes Playing if open, else only moves the focus to the screen's
heading (after Playing, the one under it), never leaving Select mode. On the phone and the tablet it
sits under the title of Playlists, Artists, Folders and an open list, which it filters; on the
desktop, in the sidebar. Typing never hijacks focus; Ctrl+K and `/` focus it (held, one press).

**TextField.** A 40 px input on `--bg-2` with a 1 px line; the placeholder in `--fg-1`. Its Enter
ends in it: where Enter submits and the sheet closes, it never presses what the focus goes back to.

**Dropdown and MultiSelect.** A button showing the value and a chevron that opens a popover listbox
(`--bg-2`, `--r-md`, `--shadow-float`) of 36 px options; the chosen option has an aqua check.
`role="combobox"` on the button with `aria-expanded` and `aria-controls`, `role="listbox"` and
`role="option"` with `aria-selected`; Up and Down move, Enter or Space picks (a held key picks once),
Esc closes, typing jumps to the first option starting with the typed letters. MultiSelect keeps the
popover open and toggles options; its button shows "None" (or the control's own word for it), one name,
or "N chosen". With `searchLabel` a MultiSelect of more than 8 options (`SEARCH_OVER`) has a 36 px search field
(`role="combobox"`, `aria-autocomplete="list"`, `aria-activedescendant` in the listbox) over its options; the field
stays while they scroll under it, and the list keeps the width it opened with. Opening the list leaves the focus on
the button (no phone keyboard by itself); a letter typed there goes into the field, where Space types, the arrows and
Enter act on the list, and Tab goes on from the button. Enter takes the entry an arrow or the typed text came to, nothing
in an empty field; on a touch screen, where no arrow was used, it is the keyboard's Done and only puts it away. An option is found by its label or by
the start of one of its `otherNames`. A long name takes a second line there. A hidden `role="status"` says how many match.
Without a field, typing jumps as above. An option may end in a short fact (`meta`: "12 songs", `--fg-1`, tabular figures), read
out after its name. The open list is
a popover (Overlays, Popovers): drawn in the shell's overlay layer against its button, so every
option can be scrolled to, seen and picked wherever the button sits, and a layer (Overlays, Layers).
Never a native `<select>`.

### Lists

**Thumb.** Artwork at 40 px (`--r-xs`), round for artists, a folder icon on `--bg-2` for folders.
Lazy-loaded; until it loads, `--bg-2`.

**Mosaic.** A square of four covers (2 x 2, no gap), `--r-md`; one picture filling the square when the user
chose a cover for the playlist, or it has fewer than four different ones; a playlist icon on `--bg-2` when it has none. 40 px in
rows and the sidebar, full width in cards.

**Equaliser.** Three 3 px aqua bars, 14 px tall, bouncing while the song plays, still while paused or
under reduced motion. Marks the playing song's row, card and sidebar item.

**TrackRow.** `--row-h` tall (56 phone, 48 desktop, at 100 % text). Anatomy: optional checkbox
(Select mode) or drag handle (edit mode), thumb, title over artist, the folder name (desktop shell
only, a storage hint), an optional note (the date the list is sorted by: in the folder's place on a
desktop shell, else a tabular caption that ends the artist's line), duration, a "more" icon button (revealed on hover with a mouse, always shown
on touch). States: playing (a 3 px aqua bar in the row's left padding, 13 px before the thumb at
every size: on the row's edge where the gutter is 16 px, the phone and the queue; aqua title, the
equaliser before the title), selected
(aqua-dim wash and a ticked checkbox), missing (a playlist line whose file is gone: disabled text,
"Missing file" under the title; never dropped), hover and press washes. Behaviour: a tap or click
selects the row alone, at once (in Select mode it ticks the row), and the second press of a double one
on the same row plays it (`doublePress.ts`: the system's double click with a mouse, two taps on the row
within 400 ms on touch); the list never moves between the two. With a mouse, Ctrl+click and Shift+click
select several; Enter plays the selection; while one row is selected the selection follows the focus;
Space plays and pauses; Delete removes from the open playlist
or queue (tier 2, toast with Undo). `role="option"` inside a `role="listbox"` with roving tabindex
(Up and Down move, Home and End). The "more" button is outside the tab order; the ContextMenu key or
Shift+F10 on the row opens the same menu.

**Row menu.** A song row's actions, opened by its "more" button, a right click, a long press on
touch, or the ContextMenu key or Shift+F10. It acts on the row's song, or on the whole selection when
the row is part of it: Play, Play next, Add to queue, Add to playlist, Go to artist and Edit tags (one song
only; Go to artist is disabled on that artist's own list), Remove from the open playlist (only while
one is open and holds the songs), and Delete as a danger item. It is the MenuButton's popover (the
same look and keys: Up, Down, Home, End, Enter or Space, typed letters, Esc and Tab close; a held key
runs one item), drawn in the shell's overlay layer against the button or at the pointer with the
popovers' one placement rule (Overlays, Popovers), because a row of a virtual list cannot hold a
popover. Open, it is a layer (Overlays, Layers). It closes when the list scrolls or the window
changes size, and the focus returns to the row. The full player's "more" offers the same items (less
Play, Play next and Add to queue, and with Equalizer) for the playing song
(FullPlayer, below).

**ListRow.** The row for artists, folders, playlists and search results: thumb, name over a meta line
(song count, "Artist", "Playlist"), a count or a chevron on the right.

**PlaylistCard.** A mosaic with the playlist's name under it (body-strong, one line, an ellipsis when
too long) and "N songs, duration" (body-sm, wrapping balanced onto a second line rather than losing
the duration at a large text size). The playing playlist's name is aqua with the equaliser. Cards
fill a grid of columns at least 150 px wide (two on the phone, four to six on the desktop). A tap or
click opens the playlist; a double click, or a double tap, also plays it: the first press has opened it,
and the second one is taken for that alone, so it presses nothing on the opened list (`secondPress.ts`:
the system's double click with a mouse, on touch a tap near the first one that begins within 400 ms of
it). The mini player uses the same rule: a second tap presses none of the buttons that came up under it.
The "more" menu holds Play, Shuffle (both off for an empty playlist), Change cover and Delete
playlist. There is no Rename: the host has no command to rename a playlist yet.

**SectionHeader.** An h3 heading with an optional text action on the right ("Show all 5").

**VirtualList.** Renders only the rows in view (plus a few above and below) for any list that can be
long (the whole library is about 2,400 tracks): fixed row height from `--row-h`, keeps the keyboard
position and the scroll position when the list changes (a list at its start stays at its start),
never animates rows in.

**Skeleton.** Placeholder rows (thumb and two lines on `--bg-2`) while the index builds; a slow
opacity pulse, still under reduced motion.

**ErrorRow.** A row on a faint danger wash with a 3 px danger bar on the left, an error icon, a plain
title and one line saying what to do, and two icon buttons: Copy log and Retry. More actions, when there are any, are small
buttons in a row under the text (a download YouTube refused). Used for a failed
download, a failed sync, an unreadable folder.

**EmptyState.** A 48 px line icon in `--fg-1`, an h2, one body-sm line, and at most one aqua text
action. Never an illustration. Copy is in [SCREENS](SCREENS.md).

### Player

**Hairline.** A 2 px aqua line scaled by the playing position (`scaleX`, moved by
`requestAnimationFrame`), on the top edge of the mini player; above the phone's tab bar.

**MiniPlayer.** 56 px on `--bg-1`, the hairline on its top edge; the cover (40 px, with a soft glow of
the artwork tint), title over artist, play/pause, next and the queue button (it opens the queue
sheet). Tap or swipe up opens the full player.

**FullPlayer.** It fills the main area at every size and measures itself against it (a size container,
`fullplayer`), so nothing is cropped and no room is left over. On the phone, above the tabs (the mini
player goes): a top row with "close" and where the music is playing from; the artwork (the largest square the width and the height left
allow, `--r-xl`); the current lyrics line and the next (from 620 px of height; a row of notes in a break); the title (h2,
two lines at most) and the artist; the position slider with times; the transport row (shuffle, previous,
the 64 px aqua play button, next, repeat); a bottom row of queue, lyrics (greyed for a song without any), equalizer, add to playlist and more. The
space between them grows with the height, the actions sit on the tabs, and it scrolls only when the
artwork is down to 132 px.
"More" is a MenuButton with the row menu's items for the playing song alone: Add to playlist, Go to
artist (which closes the player), Edit tags and Delete; Play next, Add to queue and Remove from a
playlist make no sense for the song already playing and are left out. Its keys and ARIA are the
MenuButton's, as the row menu's. The background is a gradient from the artwork tint into `--bg-0`.
Swipe down or Esc closes it (after closing its More menu, when that is open); the focus then goes by
the focus rule (Accessibility), a click on the player bar's button counting as a pointer's.
On a shell wide enough for the player bar (720 px) it leaves the transport to the bar and lays out by
the main area's own size:

| Main area | Without lyrics | With lyrics |
|---|---|---|
| wider than high | the artwork (44 % of the width, limited by the height, at most 880 px) beside the text, the pair centred | from 800 x 560: artwork over text in one column (38 %), the lyrics the other, full height; smaller: the Lyrics button swaps the artwork for them |
| higher than wide, or under 600 px | the artwork over the text, centred | from 600 x 680: artwork and text side by side on top, the lyrics below; smaller: the button |

The text is where it plays from, the title (24 to 60 px, following the width; four lines at most, long
words break), the artist, facts such as length and format, and the action row. With timed lyrics that have no
column and are not open, the current line (h3, `--fg-0`) and the next (body, `--fg-1`) sit on top of it, as the
phone has them under its artwork: one button that opens the lyrics, its press area reaching out to the left of the
words (never past the text's right edge). Beside a column, or with the lyrics open, they would say the same twice and
are not there. They go as they open the lyrics, so they never keep the focus: a click leaves it where it was (as the
Lyrics button's does), and Enter on them gives it to the Lyrics button, still there, which closes them again.

**The Lyrics button of a song without lyrics** is there on every size, the column's too (the column's own song has no
button), greyed: `--fg-disabled`, `aria-disabled` and not `disabled`, so the keyboard reaches it and a press works,
described as "No lyrics for this song" (its tooltip too). A press keeps the focus where it was, as the real button's
does, and shows a toast that says why, with one action: Look up lyrics, or Settings while the lookups are off
([SCREENS](SCREENS.md#playing)). While its lyrics are looked up it is the lookup's own indicator: `aria-busy`,
described and titled "Looking up lyrics for this song", `--fg-1` instead of the grey, its icon pulsing in opacity (1 to
0.35, 1.4 s each way; still under reduced motion). Greyed or not it is one button in one place, so a focus on it
stays when the next song's lyrics come or go, and the row never moves while they are read.

**PlayerBar** (tablet and desktop). 80 px (72 on a tablet) on `--bg-1`, three zones: now playing (56 px
cover with the tint glow, title over artist, together one button that opens and closes the full
player, its title underlined under the pointer; each artist's name over it a link of its own to that artist's songs,
`ArtistNames`, underlined under the pointer, as on the Playing screen; add to playlist); the transport (shuffle, previous, the
40 px aqua play button, next, repeat) over the position slider with times; tools (lyrics, equalizer, queue, volume
icon and a 96 px volume slider, open the full player). The Lyrics button is the full player's (`LyricsButton`): aqua
while the lyrics are on screen, greyed for a song without any. On a tablet the times and the volume slider
hide.

**QueueSheet / Queue.** The play queue: a sticky "Now playing" row, then "Next from <source>" rows
(and "Next in queue" for songs added with Play next or Add to queue). Rows drag to reorder (handle with
a mouse, long-press on touch) and swipe left to remove (Delete or X with a keyboard); a tap or click
picks a row (the selected wash, which then follows the focus) and a double one, or Enter, plays it, by
the song rows' rule (`doublePress.ts`), except that a screen reader's press (one click of no pointer)
plays it at once, as a row here has no menu; footer buttons
Save as playlist and Clear (Clear asks first). It lives in the right pane wherever the pane fits (a
desktop window at least 600 px tall), and Q or the player bar's queue button toggles the pane;
everywhere else (the phone, the tablet, a short window) it is a 92 % sheet, opened by the queue
buttons of the mini player, the player bar and the full player.

**LyricsPane.** Plain or timed lines. Timed lines: the current line in `--fg-0` at h3, the rest
`--fg-1`, the pane scrolls to keep the current line a third from the top; tapping a line seeks there
(and leaves the focus where it was, so Space stays play and pause). After the user scrolls the lines
themselves the pane leaves them alone for 4 s, then follows again. While no line is current yet it
is at its top. Lines of one time are current together and the first is placed. Each line runs in its own
direction (`dir="auto"`). One line is in the tab order; Up,
Down, Home and End move between the lines. The lines are h2 in the full player's column and h1 in a
large one, and fade at the pane's edges (not under `prefers-contrast: more`).
A break in the singing is a row of its own: the `music` icon at 1.2 em of the line's size, top-aligned so the row is
exactly as high as a line of words, in the line's colours (`--fg-1`, `--fg-0` while current); a button named "Music"
that seeks to where the break starts and takes part in the arrow keys like a line. The rows are there from the start,
so one that becomes current only changes colour. Where a break is, by numbers: `app/src/design/lib/lyricBreaks.ts`
([DECISIONS](DECISIONS.md)). The two lines of the full player show the same icon (1.25 em) in the first line's place.
A lilac outline badge "Generated" when the lyrics were not written by a person. Empty state when there
are none; the full player shows no pane for a song without lyrics, and its Lyrics button greyed.

### Shell and navigation

**Shell.** The size container and its grid areas (sidebar, main, right pane, player bar, bottom
block); overlays (sheets, popovers, toasts) are inside it so they follow the same container queries.

**ScreenHeader.** One row with the title (h1 on the phone, display on the desktop), the counts beside
it (body-sm `--fg-1`; on the desktop on the title's baseline) and at its end up to two icon actions
(or a small Button on the desktop, such as New playlist). Below the desktop width (the phone, and the
tablet, whose rail has no room for it) the search field under the row and, while searching, the chips
under the field; on the desktop the field is the sidebar's. The actions come after the field in the
document, drawn at the end of the title's row by the grid, so Tab reaches the field first, as on the
desktop where it heads the sidebar. Below the desktop width the title wraps onto a second line rather
than give way to the counts and actions (at 130 % text a short name does not fit beside them), and
ends in an ellipsis only past two lines.

**Tool row** (an open list). Two parts. First Play, Shuffle and Select; then what the list shows: the Genre
MultiSelect (`GenreFilter`), Clear (a text button, only while a genre is ticked) and, at the end, the
Sort Dropdown. Both are in one row where there is room; on the phone, and wherever there is not, the
second takes a row of its own. That never depends on what is ticked: the row keeps the height Clear
needs, and its lists give way to each other with an ellipsis, so ticking a genre never moves the songs
(checked at 360 px and at 130 % text, `genres.spec.mjs`). Clear pressed with the keyboard gives the focus
to the Genre list, with a pointer to the heading. With no genre in the list the Genre control is
disabled and says "No genres yet" in `--fg-1`, as text to read. A hidden `role="status"` says how many
songs are shown while a genre is ticked.

**BottomTabs** (phone). Four tabs: Playlists, Artists, Folders, Playing; 56 px plus the bottom inset on
`--bg-0` with a 1 px line on top. Icon over a caption label; the active tab aqua, with a short aqua bar
on the tab bar's top edge that slides to it. No pills. Playing is disabled while nothing plays
(`--fg-disabled`, inert), the same as the sidebar's and the rail's Playing item. Hidden under the
full player. `role="tablist"`; keys 1 to 4 switch tabs with a keyboard.

**DesktopSidebar.** 240 px (200 to 320 by dragging its edge; collapses to the 72 px rail with the
sidebar button), on `--bg-0` with a 1 px line on its right: the wordmark (aqua mark and "Soundhood"),
the search field, four nav items (icon, label, count; the current one on `--bg-1` with an aqua icon;
Playing, while nothing plays, `--fg-disabled` with no hover and not clickable, as the phone's tab; the
rail's icons the same) and a fifth, Download, while the downloader is on (it opens "Where should this go?" with an empty
link), "Playlists" with a new-playlist button and the list of playlists (mosaic, name, the equaliser
on the playing one), and a footer with Settings and the collapse button. The list's rows are as wide as
the list, so the hover, the current and the drop backgrounds are too; a long name ends in an ellipsis
and the list never scrolls sideways. A double click on a playlist plays it, as on its card. Tracks dragged from a list
onto a playlist here are added to it (tier 2, toast with Undo); songs it already holds are left out,
and a drop that adds nothing says so in a toast without Undo.

**RightPane** (desktop). 320 px on `--bg-0` with the artwork tint across its top 40 %; holds the Queue.
Open or closed is remembered. A click on its toggle that opens it gives it the focus (no ring).

### Overlays

**Layers.** Everything that floats over the screens is a layer, with one rule: a sheet (and a sheet
over a sheet), the first-launch setup, a Dropdown's or MultiSelect's open list, and a menu (a
MenuButton's, a song's row menu). Only the layer on top takes the keys heard on the window: while a
list or menu is open none of them acts behind it (Ctrl+K and "/" leave the search alone; 1 to 4, the
phone's tabs included, Ctrl+A, the list keys, Q and Ctrl+L do nothing), its letters jump within it,
and Esc closes it first, wherever the focus is. A sheet that opens by any path (Ctrl+comma, a pasted
or shared link, a button, a menu item) closes every open list or menu first, so a popover is never
drawn over a newer sheet, and the control that opened the list or menu counts as that sheet's
opener. Nothing opens under the first-launch setup: a link shared to the phone while it is up waits,
and its sheet opens when the setup closes. `topLayer` (Sheet.tsx) is the one question every key
asks; `docs/SHORTCUTS.md` has the keys. A list or menu belongs to the sheet or setup its button is
in: a sheet opening with one of its own lists open leaves that one open.

**Popovers.** A Dropdown's or MultiSelect's open list, a MenuButton's menu and a song's row menu are
drawn in the shell's overlay layer (the Shell provides it), above every sheet and under the toasts,
never inside the sheet body or pane their button sits in, so nothing that scrolls clips them. One
placement rule (`placePopover`): below the button, start-aligned (a row menu end-aligned with its
button, or at the pointer); above only when it does not fit below and there is more room above, so
on the side where it fits whole when one does; capped (8 px from the shell's edge, then scrolling
inside, never moving what is behind it) only when it fits on neither; a menu at the pointer instead
slides over the pointer until it fits whole; right-aligned when it would leave the shell on the
right, never outside it. A list or MenuButton's menu follows its button while it is open (a sheet
still sliding in, a resize) and closes when its button scrolls out of sight. A list with a search field stays on the side it opened to,
its field where it was, while the list gets shorter; while someone types in it, it never closes by itself, and where a phone
keyboard leaves too little room beside the button it takes the top of what is left. A row menu closes when
the list scrolls or the window changes size, never on its own scroll; either way the focus goes by
the focus rule (Accessibility). Home, End and type-ahead scroll the active option into view inside
the list. With the owner's 29 playlists "Where should this go?" shows every one, at every size
(`reach.spec.mjs`). Outside a shell (a fixture page) a popover sits in place.

**Modal / Sheet.** Every dialog is one component: on the phone a bottom sheet (rounded top `--r-xl`, a
32 x 4 grabber in `--fg-2`, swipe down or tap the backdrop to close), on wider shells a centred panel
(at most 640 px wide, `--r-xl`, `--shadow-float`). A title (h2) and a close button; a body that scrolls;
a footer with the actions right-aligned: the primary as the aqua pill (40 px), a destructive action as
the danger pill, Cancel as a text button. On open the focus moves to the sheet itself, so its title is
read out, and the panel draws no focus ring for it (the ring belongs to the controls inside); a sheet
built around one field starts in that field instead (Edit tags, New playlist, "Where should this go?"
opened with an empty link). Where the focus starts is decided once, when the sheet opens: typing into
its field never moves the focus again. Focus is trapped in the sheet; when the control that has it goes
away (a link removed from Links waiting) it moves to the control that takes its place, else the one
before it, else the sheet itself; a focus given to anything behind the sheet (a focus given back in the
full player) or fallen to the page from anywhere (a toast that had it left) comes back to what had it in
the sheet, else the sheet; Esc closes; the focus then goes by the focus rule (Accessibility: Settings'
Add, disabled once its link is taken, sends it to the sheet). A sheet opened from another one (Settings,
then "Where should this go?", the log or the links waiting; the queue sheet, then New playlist or "Clear
the queue?") goes on top of it with its own backdrop, whatever order the app mounts them in: the newest
open sheet is the one drawn on top, the one the focus, Tab and Esc work in, and the one the keyboard
shortcuts ask about. `role="dialog"`, `aria-modal`, labelled by its title.

**Toast.** Bottom centre, above the mini player or the player bar, `--bg-3`, `--r-md`,
`--shadow-float`, body-sm text and at most one text action: Undo (a tier-2 playlist change, a song
taken out of the queue), Retry (a failed download), Cancel (the phone's running download), Look up lyrics
(the Lyrics button of a song without lyrics) or Settings (a link that arrived while the downloader is off; that
button while Online lookups are off, opening Settings at them). Stays 4 s from when shown (the clock stops while
hovered or focused). The stack holds two: at most two toasts exist, the newest at the bottom; a third
pushes the oldest out, dismissed with its timer, never shown later (A, B, C, A shows C and A, then
nothing). An Undo toast pushed out is gone (its change stays undoable: Settings, Undo last change).
**Press guard:** an action ignores presses until 400 ms after its latest change (its toast came, moved
or changed its action; `aria-disabled`), not for another toast's change or a download's progress: a
double tap never presses what came or slid under it. So moves never starve it, a deliberate press
(a click starting a sequence; later clicks never press) acts despite a move after 0.5 s of ignored
ones (at most 2 s apart) and two moves, never within 400 ms of its coming or a change of action. A
toast leaves before its action runs (a refused Undo comes back, pushing nothing out); after a click
acted, the rest of its sequence reaches nothing; its focus goes to the sheet on top, else the heading.
Every toast is its own, the newest, in the same words or not (A pressed twice shows two "Added ... to
the queue"). Only a notice sent with a key stands for an earlier one of its key, back as the newest,
its 4 s started again (the unreadable settings at startup). A download toast stays while the download
runs, with a purple progress line, and is not pushed out while another can go. It is not drawn while a sheet
with a footer, a list or a menu is open (it would lie over their controls for minutes), and comes back as
new, so its action ignores presses for 400 ms then too. `role="status"`.

**NoticeBar.** For something that goes on for a while and needs to be seen (a download that waits, because YouTube refused it
or the PC needs ffmpeg first; one bar at a time, ffmpeg's first): docked in the shell between
the main area and the player, on `--bg-1` with a 3 px `--warn` bar on its left, an icon, a title (body-strong), a line or two
(body-sm, `--fg-1`) and small buttons, in a row of their own when it is narrower than 640 px. On the phone its text is one line
in the full player and while a text field of the main area has the focus. It takes room of its own, so it covers nothing;
sheets, lists and menus lie over it, toasts float above it. At most half the shell's height, then it scrolls. No aqua fill:
its one link ("Why?") is aqua text. A named region; a hidden `role="status"` beside it speaks it once, and again only when it
says something new, never for a countdown. Its buttons follow the toasts' press guard. When it goes with the focus in it, the
focus goes to the sheet on top, else the heading.

**SettingsSheet.** One component on every device: the phone's settings sheet and the desktop's
Ctrl+comma dialog. Chips on top, always in view, go to a group; the chip of the group in view is
pressed. Groups in this order, each a heading (h3, with a lilac icon) over a card (`--bg-0` with a line): Library, Song tools, Sound,
Playback, YouTube, Online lookups, Lyrics, Proton Drive, Car, Appearance, Log, About. A row is a label (body-strong) with an
optional help line (body-sm, `--fg-1`) and one control on the right: a Switch, a Dropdown, a small
Button, or a value with a chevron that opens a sub-sheet. One row is both (SwitchValueRow, the equalizer's): its text with a
chevron opens the sheet, and a Switch behind a line at its end, 44 px high and wide at least, turns it on and off. A group appears only when it has a row that
works in this version; rows arrive with the phase that builds them. Copy log is in Log on every
device. YouTube opens with the **Downloader** switch: while it is off, every download control is
hidden (the rest of the group, the sidebar's and the rail's Download item) and a link that arrives
(Ctrl+V, a share) gets a toast with a Settings action instead of "Where should this go?". A new
install starts with it off, an existing install keeps it on. Under About sits the hidden Developer
group (Test library, self-test, Rebuild index), shown and hidden by 7 taps on the version row on the
phone or Ctrl+Alt+Shift+D on the PC.

**BatchReport.** The modal that ends every tier-1 batch (tag writes, moves, renames, deletes, clean-ups; the 349
rule): a title saying what was done ("Moved 3 songs to the bin"), counts (done, skipped with the reason,
failed), the rows with before and after, and two buttons: **Undo this batch** and Done. It never closes
by itself: no timer, a backdrop tap does nothing, Esc counts as Done. Over eight rows the list is a
VirtualList in a tall sheet. A selection is still one journaled change per song, so the report keeps
the id each change's own report carried, and Undo this batch undoes exactly those, newest first,
whatever came after them, stopping at the first one that is refused with a line naming it; the report
that follows counts what was really undone ("Undid 2 of 3 changes"). Undo this batch is left out when
nothing was applied and on the report of an undo. A done row's second line is "Was ...", or a note of
what was done (a clean-up: "Took out: comment, description", "Title was Glass - Salt Harbour"). While its undo runs the Undo button waits;
`undoingLabel` is what it says then (a clean-up: "Undoing 120 of 2400").

**TidyRow.** A proposed change waiting for a tick in Tidy (Phase 2): a checkbox, before and after
(changed parts in `--fg-0`, unchanged in `--fg-1`), a confidence hint, and the reason.

**SelectModeBar.** In Select mode, and while two or more songs are chosen (Ctrl+click and Shift+click
with a mouse); never for one song chosen outside Select mode, where it would move the list under the
second press of a double click (a click that leaves one song chosen of several keeps the bar for a
second longer, for the same reason):
Leave Select mode (`close`), "N chosen", Select all or Select none (words), then the actions as icon
buttons, most used first: Add to playlist, Edit tags (one song only) and, on a playlist's list, Remove
from it (`playlistRemove`, disabled while none of the chosen songs is in it); the rarer ones in a
"More actions" menu: Move to folder (only on a folder's list or All songs, the storage views), Play
next (on an artist's list) and Delete as a danger item ("Delete" while nothing is chosen, then "Delete
song", "Delete 3 songs"). Below the desktop width the bar keeps four buttons, Leave, two actions and
More actions, and the two are chosen by the kind of list, never by the selection, so no button turns
into another under a finger: a playlist, Add to playlist and Remove from it; a folder or All songs,
Add to playlist and Move to folder; an artist, Add to playlist and Play next. They are disabled while
the selection cannot use them. The menu there starts with Select all (or Select none) and holds
every other action, Edit tags among them, so every action stays reachable without a row of six
glyphs. Play and Add to queue are not on it; the rows' menu has them for a selection. It stays in
view at the top of the list; below the desktop width it takes the screen header's place and the
focus Select had (`tabindex="-1"`, no ring); on the desktop it sits above the list and takes the
focus of a Select a pointer pressed. Esc or Leave ends Select mode; then the focus rule (Accessibility).

**Where should this go? sheet.** After a link is shared or pasted, or from the sidebar's Download item
with an empty link: the link, the folder it lands in (a Dropdown with "New folder"), the playlists it
joins (a MultiSelect), and Cancel, Queue and the primary Download.

**Equalizer sheet.** A SwitchRow ("Use the equalizer"), the Preset Dropdown, the ten BandSliders and the buttons Reset, Save as
and Delete; off, all but the switch is off. Every change acts at once, so it has no footer and no aqua. Save as opens a small
sheet with the name and the one aqua Save (Replace, once it was asked).

**Playlist cover sheet.** A preview square (280 px, 96 px and kept in view while songs are looked through, but not in a
window lower than 540 px), what it
shows in body-strong with a body-sm line under it (two lines each beside the small preview, then an ellipsis), the ways to a cover as buttons that wrap (the one that is on, the
mix or the open songs, on `--bg-3`), then the songs' covers as a grid of at least 88 px squares and the search with its
rows. A picture that can be moved is a `role="slider"` with its place in words (`aria-valuetext`); the grid and the rows
are listboxes with one Tab stop each. The primary is Save.

**Onboarding.** Three skippable steps, one screen each, shown once on a first launch: Library (the
folder, or the phone's All-files permission then the folder; the index builds in the background with a
progress row), Online lookups (one switch, off, two lines saying what it enables and that nothing is
sent otherwise), YouTube helper (Enable downloader, off; "Keep download helper updated", off). The aqua
mark on the first step, no illustrations; EmptyState styling. Skipped by the upgrade rule when an
existing install is found ([DECISIONS](DECISIONS.md)), except that an existing install with no music
folder set is shown the Library step alone. On the phone a small text button under the folder button,
"Type the path instead", becomes a path field with Use and one help line (the reason, when it opened by itself);
Settings has the same under its Music folder row. While a folder is read, Use and the folder button look off but
keep the focus. Android's All-files permission is asked when the app starts. Tab
stays inside it, as in a sheet. When it ends (Done, Skip on its last step) the focus goes to the main
area.

## Accessibility

- Text 4.5:1 or better: only `--fg-0`, `--fg-1`, `--aqua` and `--lilac` on `--bg-0`, `--bg-1`,
  `--bg-2` (checked by `tools/contrast-lint.mjs`); UI boundaries 3:1 or better.
- A 2 px aqua outline on `:focus-visible` everywhere, never removed. A control that hides its own
  outline hands the same ring to the box that holds it: the search field's frame while its input has
  the keyboard (Tab, Ctrl+K, "/"), a playlist card's whole face. Exceptions, with nothing to press:
  a sheet's panel on open, a screen's heading after a navigation, the selection bar, the queue pane.
  `tools/screenshot/focus.spec.mjs` tabs through Playlists, an open playlist and Settings at every
  size and checks every stop's ring.
- Roving tabindex in lists; every icon button has an `aria-label`; the now-playing title and toasts are
  live regions.
- A held key is one press, on every control, by one rule on the window (`heldKeys.ts`, installed by
  the Shell, heard in the capture phase before any handler): the auto-repeated keydowns of a held
  Enter or Space are dropped on every control that acts on them (buttons of every kind, the mini
  player's play among them; switches; checkboxes; a list's options and the list; menus and their
  items; tabs; song rows; links), and those of a held Enter in a text field, where Enter submits or
  saves. Holding Enter on Remove removes one link even when the focus lands on the next Remove, and
  a held Enter on Edit tags opens the editor without saving it. The repeats of a key whose press ran
  a shortcut do nothing at all (a held Space never scrolls, a held "/" types no "/"). Space in a field,
  Enter in a text area, and the arrows, Page Up and Down, Home and End in lists and sliders still
  repeat (`tools/screenshot/presses.spec.mjs`).
- The focus never falls to the page. **The focus rule** for all that opens over a screen with an
  opener (a sheet, a list or menu, Select mode, the queue pane, Playing; `useFocusReturn.ts`):
  opened and closed with the keyboard, back to the opener while it can take it; opened or closed
  with a pointer (even on a control the keyboard had reached, or the toggle that closes it) or with
  the opener gone, to where the layer under it starts (the sheet below, else the screen's heading),
  so Space never presses the opener again; a song row a pointer chose keeps it. After a navigation
  (Enter on a card or a row, Back, 1 to 4, a click or tap on a card, on Back, on a sidebar item or
  tab) it goes to the new screen's heading or the full player's title (`tabindex="-1"`, no
  scrolling; `useScreenFocus`), never to a button, card or row: Space stays play and pause, Ctrl+E
  with nothing chosen edits the playing song, no row's More shows, Tab leads in, a grid scrolled
  back to keeps its place, Tab from a heading out of sight goes to the first card or row in view
  (`mainTab.ts`). A sidebar item reached with the keyboard keeps it, as does the search field.
- The layout survives 130 % text size (photographed in the visual suite).
- `prefers-reduced-motion` and `prefers-contrast: more` are honoured (above).

## Rendering floor

Android System WebView on the phone (Chromium 140 is the floor), WebView2 Evergreen on Windows,
WebKitGTK on Linux. `linear()` easing, view transitions, scroll-driven animations and
`backdrop-filter` are progressive enhancements with solid fallbacks. Container queries,
`color-mix()` and `:focus-visible` are required and present on all three.

## Verification

- **Visual suite** (Playwright, [TESTING](TESTING.md#visual-suite)): every screen and every component
  fixture page at 390 x 844, 834 x 1194, 1280 x 800 and 1920 x 1080 in the default mode, and the
  screens (Playlists, Artists, Folders, an open playlist, Playing, Queue, Search, Settings) and every
  component fixture page at 390 x 844 and 1280 x 800 with reduced motion, more contrast and 130 %
  text, against committed baselines (0.2 % tolerance). The settings sheet is photographed over
  Folders: blurred aqua and purple covers read as blue chrome to the blue scan.
- **Parity grid**: the parity screens' phone and desktop shots side by side
  ([TESTING](TESTING.md#evidence-rules)); every difference must come from the container size, the
  pointer, or what the host can do (as [SCREENS](SCREENS.md) lists it).
- **Lints**: token lint, contrast lint, blue scan, hygiene lint.
- **Real devices**: the Windows WebView2 window and the phone, with the Test library, committed under
  `docs/evidence/phase-1/`.
