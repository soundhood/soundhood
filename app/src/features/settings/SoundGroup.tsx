// Settings, Sound: the equalizer. The row opens its sheet; the switch on its right turns it on and off.
import { SettingGroup, SwitchValueRow } from "../../design";
import { useApp } from "../../app/context";

export function SoundGroup() {
  const { equalizer } = useApp();
  return (
    <SettingGroup title="Sound" icon="volume">
      <SwitchValueRow
        label="Equalizer"
        help={equalizer.on ? equalizer.name : "Off"}
        checked={equalizer.on}
        onChange={equalizer.setOn}
        onOpen={() => equalizer.setOpen(true)}
      />
    </SettingGroup>
  );
}
