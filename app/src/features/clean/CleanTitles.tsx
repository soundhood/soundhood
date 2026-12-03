// "Titles and artists" of a clean-up: a part that opens, with the songs whose title or artist came from a video. One
// row per song with its tick: the title now, what goes of it struck through, under it the new one, and the artist when
// it changes; those to look at say why. A library of thousands stays quick: a row is drawn again only when it changes.
import { memo, useId, useState, type ReactNode } from "react";
import { Icon } from "../../design";
import { useApp } from "../../app/context";
import type { CleanScan } from "./cleanWords";
import { TickGroup } from "./TickGroup";
import { TickRow } from "./TickRow";
import { titleGroups, titleParts, titlesHelp, type TitleProposal } from "./titleWords";

/** A line of a row: what is seen, and the sentence that is read out instead. */
function Line({ className, said, children }: { className: string; said: string; children: ReactNode }) {
  return (
    <span className={className}>
      <span className="visually-hidden">{`${said}. `}</span>
      <span aria-hidden="true">{children}</span>
    </span>
  );
}

function OldTitle({ song }: { song: TitleProposal }) {
  if (!song.old_title) return <>No title</>;
  return titleParts(song.old_title, song.title).map((p, i) => (
    <span key={i} className={p.gone ? "TitleRow-gone" : undefined}>
      {p.text}
    </span>
  ));
}

function NewNames({ song }: { song: TitleProposal }) {
  return (
    <>
      {song.old_title !== song.title && (
        <Line className="TitleRow-new" said={`New title: ${song.title}`}>
          <Icon name="chevronRight" size={16} />
          {song.title}
        </Line>
      )}
      {song.old_artist !== song.artist && (
        <Line className="TitleRow-artist" said={`Artist now: ${song.old_artist || "none"}. New artist: ${song.artist}`}>
          {"Artist: "}
          <span className="TitleRow-gone">{song.old_artist || "none"}</span> <Icon name="chevronRight" size={16} />
          <span className="TitleRow-newArtist">{song.artist}</span>
        </Line>
      )}
      {!song.certain && <span className="TitleRow-why">{song.reason}</span>}
    </>
  );
}

interface TitleRowProps {
  song: TitleProposal;
  checked: boolean;
  onTick: (paths: readonly string[], on: boolean) => void;
}

const TitleRow = memo(function TitleRow({ song, checked, onTick }: TitleRowProps) {
  return <TickRow label={<OldTitle song={song} />} help={<NewNames song={song} />} checked={checked} onChange={(on) => onTick([song.path], on)} />;
});

/** `alone`: there is nothing else to choose, so it starts open. */
export function CleanTitles({ scan, alone }: { scan: CleanScan; alone: boolean }) {
  const { clean } = useApp();
  const [open, setOpen] = useState(alone);
  const id = useId();
  const { ticked, tickTitles } = clean;
  return (
    <div className="CleanTitles">
      <button type="button" className="SettingRow is-clickable" aria-expanded={open} aria-controls={open ? id : undefined} onClick={() => setOpen(!open)}>
        <span className="SettingRow-text">
          <span className="SettingRow-label">Titles and artists</span>
          <span className="SettingRow-help">{titlesHelp(scan.titles, ticked)}</span>
        </span>
        <span className="SettingRow-value">
          <Icon name={open ? "chevronUp" : "chevronDown"} size={20} />
        </span>
      </button>
      {open && (
        <div id={id}>
          {titleGroups(scan.titles).map((g) => (
            <TickGroup
              key={g.id}
              title={g.title}
              help={g.help}
              items={g.songs}
              ticked={g.songs.filter((s) => ticked.has(s.path)).length}
              onAll={(on) => tickTitles(g.songs.map((s) => s.path), on)}
              row={(s) => <TitleRow key={s.path} song={s} checked={ticked.has(s.path)} onTick={tickTitles} />}
            />
          ))}
        </div>
      )}
    </div>
  );
}
