// Settings, Online lookups: the one switch above the services, with what leaves the device in one sentence, and
// under it, while it is on, each service and "Clean up and enrich new downloads". The host reads these from the settings
// store before every lookup and while one runs (app/src-tauri/src/enrich/switches.rs).
import { SettingGroup, SwitchRow } from "../../design";
import { useApp } from "../../app/context";
import { CLEAN_NEW, WHAT_IS_SENT } from "../enrich/enrichWords";

export function LookupsGroup() {
  const { prefs } = useApp();
  return (
    <SettingGroup title="Online lookups" icon="globe">
      <SwitchRow
        label="Online lookups"
        help={prefs.unreadable ? `Off: the settings could not be read (see the log). ${WHAT_IS_SENT}` : WHAT_IS_SENT}
        checked={prefs.lookups}
        onChange={prefs.setLookups}
      />
      {prefs.lookups && (
        <>
          <SwitchRow label="MusicBrainz" help="Titles and artists, release years, albums and genres, from musicbrainz.org" checked={prefs.musicbrainz} onChange={prefs.setMusicbrainz} />
          <SwitchRow label="LRCLIB" help="Lyrics, from lrclib.net" checked={prefs.lrclib} onChange={prefs.setLrclib} />
          <SwitchRow
            label="Clean up and enrich new downloads"
            help={CLEAN_NEW}
            checked={prefs.newDownloads}
            onChange={prefs.setNewDownloads}
          />
        </>
      )}
    </SettingGroup>
  );
}
