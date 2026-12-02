// The music folder's path, typed (the phone): for the folders Android's picker does not give. A small
// button shows the field and hands it the focus; the picker stays the way to choose until then.
import { useId, useLayoutEffect, useRef, useState } from "react";
import { Button, TextField } from "../../design";
import { useApp } from "../../app/context";
import { PHONE_MUSIC } from "../../lib/folderPicker";
import type { FolderChoice } from "./useFolderChoice";

function PathField({ choice }: { choice: FolderChoice }) {
  const { lib } = useApp();
  const help = useId();
  const field = useRef<HTMLInputElement>(null);
  // The test library's path is never shown.
  const inUse = lib.folder && !lib.fixtureOn ? lib.folder : PHONE_MUSIC;
  // What was typed over the folder in use. Another one was chosen since: Use must not go back.
  const [typed, setTyped] = useState({ over: inUse, path: inUse });
  const path = typed.over === inUse ? typed.path : inUse;
  // The button that asked for the field is gone, or another press found that only the path works.
  useLayoutEffect(() => field.current?.focus(), [choice.asked]);

  return (
    <div className="FolderPath">
      <div className="SettingRow-inline">
        <TextField
          ref={field}
          aria-label="Music folder path"
          aria-describedby={help}
          placeholder={PHONE_MUSIC}
          value={path}
          onChange={(e) => setTyped({ over: inUse, path: e.currentTarget.value })}
          onKeyDown={(e) => {
            if (e.key === "Enter") void choice.use(path);
          }}
        />
        {/* Not disabled while a folder is read: the keyboard would lose its place. */}
        <Button small onClick={() => void choice.use(path)} disabled={!path.trim()} aria-disabled={choice.reading ? true : undefined}>
          Use
        </Button>
      </div>
      <p className="FolderPath-help" id={help}>
        {choice.why || "Android does not let you pick the top of the storage or the Download folder. Type the path of those here."}
      </p>
    </div>
  );
}

export function FolderPath({ choice }: { choice: FolderChoice }) {
  if (choice.asked) return <PathField choice={choice} />;
  return (
    <Button small variant="text" className="FolderPath-ask" onClick={choice.showField}>
      Type the path instead
    </Button>
  );
}
