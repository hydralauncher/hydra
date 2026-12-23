const API_URL = "https://itunes.apple.com";
const STORE_COUNTRY = "US";
const SEARCH_LIMIT = 15;
const LARGE_ARTWORK_SIZE = 300;

export interface MusicTrack {
  id: string;
  title: string;
  artist: string;
  album: string;
  artworkUrl: string | null;
  previewUrl: string;
  storeUrl: string;
}

interface ItunesResult {
  kind?: string;
  trackId?: number;
  trackName?: string;
  artistName?: string;
  collectionName?: string;
  artworkUrl100?: string;
  previewUrl?: string;
  trackViewUrl?: string;
}

// Apple renders sizes other than 100px on first request, which can take seconds.
export const largeArtwork = (url: string) =>
  url.replace(
    /\/100x100bb\./,
    `/${LARGE_ARTWORK_SIZE}x${LARGE_ARTWORK_SIZE}bb.`
  );

/** The song's iTunes Store page, where the plain link opens Apple Music. */
export function itunesStoreUrl({ storeUrl }: MusicTrack) {
  const url = new URL(storeUrl);
  url.searchParams.set("app", "itunes");
  return url.toString();
}

export class ItunesBusyError extends Error {}

const lookups = new Map<string, Promise<MusicTrack | null>>();

const toTrack = (item: ItunesResult): MusicTrack | null => {
  if (item.kind !== "song") return null;
  if (!item.trackId || !item.trackName) return null;
  // Apple allows a preview only next to a link to the song in its store.
  if (!item.previewUrl || !item.trackViewUrl) return null;
  return {
    id: String(item.trackId),
    title: item.trackName,
    artist: item.artistName ?? "",
    album: item.collectionName ?? "",
    artworkUrl: item.artworkUrl100 ?? null,
    previewUrl: item.previewUrl,
    storeUrl: item.trackViewUrl,
  };
};

async function request(
  path: string,
  params: Record<string, string>,
  signal?: AbortSignal
) {
  const query = new URLSearchParams({ ...params, country: STORE_COUNTRY });
  const response = await fetch(`${API_URL}/${path}?${query}`, {
    credentials: "omit",
    referrerPolicy: "no-referrer",
    signal,
  });
  if (response.status === 403 || response.status === 429) {
    throw new ItunesBusyError("iTunes rate limit reached");
  }
  if (!response.ok) throw new Error(`iTunes answered ${response.status}`);
  const body = (await response.json()) as { results?: ItunesResult[] };
  return (body.results ?? [])
    .map(toTrack)
    .filter((track): track is MusicTrack => track !== null);
}

export async function searchTracks(term: string, signal: AbortSignal) {
  const tracks = await request(
    "search",
    { term, media: "music", entity: "song", limit: String(SEARCH_LIMIT) },
    signal
  );
  for (const track of tracks) lookups.set(track.id, Promise.resolve(track));
  return tracks;
}

export function lookupTrack(id: string) {
  const hit = lookups.get(id);
  if (hit) return hit;
  const lookup = request("lookup", { id }).then(
    (tracks) => tracks.find((track) => track.id === id) ?? null
  );
  lookups.set(id, lookup);
  lookup.catch(() => lookups.delete(id));
  return lookup;
}
