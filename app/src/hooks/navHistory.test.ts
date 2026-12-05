// The history behind Back (navHistory.ts).
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { createNavHistory, samePlace, type Place } from "./navHistory";

const at = (tab: Place["tab"], more: Partial<Place> = {}): Place => ({ tab, detail: null, query: "", returnTo: null, playing: false, ...more });
const playlist = (name: string, more: Partial<Place> = {}) => at("playlists", { detail: { kind: "playlist", name }, ...more });
const artist = (name: string, more: Partial<Place> = {}) => at("artists", { detail: { kind: "artist", name }, ...more });
const always = () => true;

/** Goes through the places in this order. */
function walk(...places: Place[]) {
  const h = createNavHistory();
  places.forEach((p, i) => i > 0 && h.go(places[i - 1], p));
  return h;
}

/** Every place Back goes to, until there is none. */
function backFrom(h: ReturnType<typeof createNavHistory>, here: Place, exists: (p: Place) => boolean = always): Place[] {
  const seen: Place[] = [];
  for (let p = h.back(here, exists); p; p = h.back(p, exists)) seen.push(p);
  return seen;
}

describe("the history behind Back", () => {
  it("goes back the way the user came", () => {
    const ways = [at("playlists"), playlist("A"), artist("X")];
    expect(backFrom(walk(...ways), ways[2])).toEqual([ways[1], ways[0]]);
  });

  it("keeps each place once, so it never goes round in circles", () => {
    const p = at("playlists");
    const a = at("artists");
    const f = at("folders");
    expect(backFrom(walk(p, a, p, a, p), p)).toEqual([a]);
    expect(backFrom(walk(p, a, f, a), a)).toEqual([f, p]);
  });

  it("keeps nothing when the place stays the same", () => {
    const a = playlist("A");
    expect(backFrom(walk(at("playlists"), a, a), a)).toEqual([at("playlists")]);
  });

  it("the open tab pressed again leaves nothing to come back to", () => {
    const p = at("playlists");
    const h = walk(p, playlist("A"));
    h.up(p);
    expect(backFrom(h, p)).toEqual([]);
  });

  it("nor do the lists and the search opened before in that tab; other tabs stay", () => {
    const p = at("playlists");
    const a = at("artists");
    const lists = walk(p, a, artist("X"), artist("Y"));
    lists.up(a);
    expect(backFrom(lists, a)).toEqual([p]);
    const found = walk(p, a, at("artists", { query: "x" }), artist("X"));
    found.up(a);
    expect(backFrom(found, a)).toEqual([p]);
    const from = walk(p, playlist("A"), artist("X"), artist("Y"));
    from.up(a);
    expect(backFrom(from, a)).toEqual([playlist("A"), p]);
  });

  it("leaves out a list that is gone, and the place the user is at already", () => {
    const ways = [at("playlists"), playlist("Gone"), artist("X")];
    expect(backFrom(walk(...ways), ways[2], (p) => p.detail?.name !== "Gone")).toEqual([ways[0]]);
    expect(backFrom(walk(...ways), playlist("Gone"))).toEqual([ways[0]]);
  });

  it("Playing is a place of its own, and a search is too", () => {
    const list = playlist("A");
    const playing = playlist("A", { playing: true });
    expect(samePlace(list, playing)).toBe(false);
    expect(backFrom(walk(list, playing, artist("X")), artist("X"))).toEqual([playing, list]);
    const found = at("folders", { query: "rain" });
    expect(samePlace(found, at("folders"))).toBe(false);
    expect(samePlace(found, at("folders", { query: " rain " }))).toBe(true);
    expect(backFrom(walk(at("folders"), found, artist("X")), artist("X"))).toEqual([found, at("folders")]);
  });

  it("the genres and the search in a list make no other place of it", () => {
    expect(samePlace(playlist("A"), at("playlists", { detail: { kind: "playlist", name: "A", genres: ["Rock"] }, query: "x" }))).toBe(true);
  });

  it("ends somewhere", () => {
    const ways = Array.from({ length: 80 }, (_, i) => artist(`X${i}`));
    expect(backFrom(walk(...ways), ways[79])).toHaveLength(50);
  });
});
