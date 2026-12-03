// The Genre list in the tool row of an open list: the genres of its songs with their counts, the most songs
// first (the counts explain the order; its search field finds a name, also by what else people call it). Ticking
// some shows the songs with any of them (useLibrary's filteredTracks, so Play, Ctrl+A, Select all and
// the queue go by what is shown). Clear, beside it while some are ticked, shows every song again. A list
// in which no song has a genre says so instead of opening.
import { Button, MultiSelect, cx } from "../../design";
import { focusIfAble, focusMainArea } from "../../design/lib/dom";
import { lastInput } from "../../design/lib/lastInput";
import { useApp } from "../../app/context";
import { otherGenreNames } from "../../lib/genres";
import { songCount } from "./trackInfo";

/** Shows every song of the open list again. What was pressed goes, so the focus goes by the focus rule. */
export function useClearGenres(): () => void {
  const { lib } = useApp();
  return () => {
    lib.setGenres([]);
    const control = document.querySelector<HTMLElement>(".GenreFilter [role=combobox]");
    if (lastInput() === "pointer" || !focusIfAble(control)) focusMainArea();
  };
}

export function GenreFilter() {
  const { lib } = useApp();
  const clear = useClearGenres();
  const on = lib.genres.length > 0;
  const none = !lib.listHasGenres && !on;
  return (
    <>
      <MultiSelect
        className={cx("GenreFilter", none && "is-none")}
        label="Genre"
        searchLabel="Search genres"
        noneLabel={none ? "No genres yet" : "All genres"}
        disabled={none || lib.genreChoices.length === 0}
        options={lib.genreChoices.map((g) => ({ value: g.key, label: g.name, meta: songCount(g.count), otherNames: otherGenreNames(g.name) }))}
        values={lib.genres}
        onChange={lib.setGenres}
      />
      {on && (
        <Button variant="text" aria-label="Clear genres" onClick={clear}>
          Clear
        </Button>
      )}
      {/* Said by a screen reader as genres are ticked; the header shows the same count. */}
      <span className="visually-hidden" role="status">
        {on ? `${songCount(lib.filteredTracks.length)} shown` : ""}
      </span>
    </>
  );
}
