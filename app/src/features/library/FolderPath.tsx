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
  const [path, setPath] = useState(lib.folder && !lib.fixtureOn ? lib.folder : PHONE_MUSIC);
  // The button that asked for the field is gone: the focus must not be.
  useLayoutEffect(() => field.current?.focus(), []);

  return (
    <div className="FolderPath">
      <div className="SettingRow-inline">
        <TextField
          ref={field}
          aria-label="Music folder path"
          aria-describedby={help}
          placeholder={PHONE_MUSIC}
          value={path}
          onChange={(e) => setPath(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void choice.use(path);
          }}
        />
        <Button small onClick={() => void choice.use(path)} disabled={!path.trim() || choice.reading}>
          Use
        </Button>
      </div>
      <p className="FolderPath-help" id={help}>
        Android does not let you pick the top of the storage or the Download folder. Type the path of those here.
      </p>
    </div>
  );
}

export function FolderPath({ choice }: { choice: FolderChoice }) {
  if (choice.typing) return <PathField choice={choice} />;
  return (
    <Button small variant="text" className="FolderPath-ask" onClick={choice.showField}>
      Type the path instead
    </Button>
  );
}
