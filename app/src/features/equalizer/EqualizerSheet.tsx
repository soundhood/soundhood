// The equalizer's sheet: the switch, the presets (the user's own first), the ten sliders, Reset, Save
// as and Delete. Every change is heard at once; there is nothing to confirm. While the equalizer is
// off the rest is off with it, so nobody moves a slider and hears nothing. Opened from Settings (Sound),
// the full player on the phone and the player bar; mounted once, in app/Overlays.tsx.
import { useEffect, useRef, useState } from "react";
import { BandSlider, Button, Dropdown, SettingRow, Sheet, SwitchRow, TextField } from "../../design";
import { useApp } from "../../app/context";
import { CANNOT_RUN } from "../../hooks/useEqualizer";
import { BANDS, bandName, bandSpoken, dbName, dbSpoken, RANGE } from "./presets";
import { choices, CUSTOM, NAME_MAX, namesake, nameProblem, ownOf } from "./settings";
import "./equalizer.css";

export function EqualizerSheet() {
  const { equalizer: eq } = useApp();
  const [saving, setSaving] = useState(false);
  const { open, settings, sound } = eq;
  const own = ownOf(settings, settings.preset);

  const help = !eq.on
    ? "Off: the sound is not changed"
    : sound.trouble
      ? CANNOT_RUN
      : sound.down > 0
        ? `The sound is ${sound.down.toFixed(1)} dB quieter, so that raised bands do not crackle`
        : "On";

  return (
    <>
      <Sheet open={open} onClose={() => eq.setOpen(false)} title="Equalizer" className="EqualizerSheet">
        <SwitchRow label="Use the equalizer" help={help} checked={eq.on} onChange={eq.setOn} />
        <SettingRow label="Preset" className="EqualizerSheet-preset">
          <Dropdown
            label="Preset"
            options={choices(settings).map((c) => ({ value: c.id, label: c.name, meta: c.own ? "yours" : undefined }))}
            value={settings.preset}
            onChange={eq.choose}
            disabled={!eq.on}
          />
        </SettingRow>
        <div className="BandSliders" role="group" aria-label="Bands">
          {BANDS.map((hz, i) => (
            <BandSlider
              key={hz}
              value={eq.gains[i]}
              min={-RANGE}
              max={RANGE}
              name={bandName(hz)}
              shown={dbName(eq.gains[i])}
              label={bandSpoken(hz)}
              valueText={dbSpoken(eq.gains[i])}
              onChange={(db) => eq.moveBand(i, db)}
              disabled={!eq.on}
            />
          ))}
        </div>
        <div className="EqualizerSheet-actions">
          <Button disabled={!eq.on || settings.preset !== CUSTOM} onClick={eq.reset}>
            Reset
          </Button>
          <Button disabled={!eq.on} onClick={() => setSaving(true)}>
            Save as
          </Button>
          {own && (
            <Button disabled={!eq.on} onClick={() => eq.remove(own)}>
              Delete
            </Button>
          )}
        </div>
      </Sheet>
      {open && saving && <SavePresetSheet onClose={() => setSaving(false)} />}
    </>
  );
}

/** The name of a new preset. One that is in use is asked about first, and only the button replaces it. */
function SavePresetSheet({ onClose }: { onClose: () => void }) {
  const { equalizer: eq } = useApp();
  const { settings } = eq;
  // Sliders moved from an own preset: most likely that one is meant.
  const [name, setName] = useState(() => ownOf(settings, settings.preset === CUSTOM ? settings.base : settings.preset)?.name ?? "");
  const [asked, setAsked] = useState(false);
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => field.current?.select(), []);

  const problem = nameProblem(settings, name);
  const blocked = problem === "empty" || problem === "long" || problem === "builtIn";
  const save = (replace: boolean) => {
    if (blocked) return;
    if (problem === "used" && !replace) {
      setAsked(true);
      return;
    }
    eq.saveAs(name);
    onClose();
  };
  const note =
    problem === "long"
      ? `A name has at most ${NAME_MAX} letters.`
      : problem === "builtIn"
        ? "That name belongs to the app. Choose another one."
        : problem === "used" && asked
          ? `You already have a preset named ${namesake(settings, name)?.name}. Replace it?`
          : "";

  return (
    <Sheet
      open
      onClose={onClose}
      title="Save preset"
      initialFocus={field}
      footer={
        <>
          <Button variant="text" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={blocked} onClick={() => save(asked)}>
            {asked ? "Replace" : "Save"}
          </Button>
        </>
      }
    >
      <div className="SheetField">
        <TextField
          ref={field}
          aria-label="Preset name"
          placeholder="Preset name"
          value={name}
          onChange={(e) => {
            setName(e.currentTarget.value);
            setAsked(false);
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.nativeEvent.isComposing) save(false);
          }}
        />
      </div>
      <p className="SheetNote EqualizerSheet-note" role="status">
        {note}
      </p>
    </Sheet>
  );
}
