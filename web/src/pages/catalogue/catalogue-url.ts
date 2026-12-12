import type { CatalogueSearchPayload } from "@types";
import {
  catalogueDefaultFilters,
  type CatalogueMode,
} from "@renderer/features";

export interface CatalogueUrlState {
  filters: CatalogueSearchPayload;
  page: number;
  mode: CatalogueMode;
}

export interface CatalogueUrlOptions {
  /** ProtonDB and Steam Deck filters only exist where their UI is shown. */
  allowProtonFilters: boolean;
}

// Short names keep shared links readable. List filters repeat their param
// (?genre=Action&genre=RPG) instead of joining with commas, because
// developer and publisher names can contain commas.
const PARAMS = {
  title: "q",
  mode: "mode",
  sort: "sort",
  platforms: "platform",
  genres: "genre",
  tags: "tag",
  developers: "dev",
  publishers: "pub",
  downloadSourceFingerprints: "source",
  releaseYear: "year",
  proton: "proton",
  deck: "deck",
  recompilation: "recomp",
  page: "page",
} as const;

const PARAM_NAMES: string[] = Object.values(PARAMS);

const SORT_SLUGS: Record<string, string> = {
  "releaseDate:desc": "newest",
  "releaseDate:asc": "oldest",
  "alphabetical:asc": "title",
  "alphabetical:desc": "title-desc",
  "hydraScore:desc": "rating",
  "hydraScore:asc": "rating-asc",
};

// The ProtonDB filter is always "this tier or better", so the URL only
// names the lowest tier.
const PROTON_TIERS = ["silver", "gold", "platinum"] as const;
const DECK_COMPATIBLE: CatalogueSearchPayload["deckCompatibility"] = [
  "playable",
  "verified",
];

// The header search's limit.
const MAX_TITLE_LENGTH = 255;

// Same bounds as the release year slider: an end at a bound means "open".
const MIN_RELEASE_YEAR = 1970;

const unique = <T>(values: T[]) => [...new Set(values)];

const readList = (params: URLSearchParams, name: string) =>
  unique(params.getAll(name).filter((value) => value.length > 0));

const parseYear = (value: string | undefined) => {
  if (!value) return undefined;
  const year = Number.parseInt(value, 10);
  return Number.isInteger(year) ? year : undefined;
};

const parseReleaseYear = (
  value: string | null
): CatalogueSearchPayload["releaseYear"] => {
  const match = value?.match(/^(\d{4})?-(\d{4})?$/);
  if (!match) return undefined;

  const maxYear = new Date().getFullYear();
  let gte = parseYear(match[1]);
  let lte = parseYear(match[2]);

  if (gte !== undefined && lte !== undefined && gte > lte) {
    [gte, lte] = [lte, gte];
  }

  if (gte !== undefined && gte <= MIN_RELEASE_YEAR) gte = undefined;
  if (lte !== undefined && lte >= maxYear) lte = undefined;

  return gte === undefined && lte === undefined ? undefined : { gte, lte };
};

/** True when the URL says anything about the catalogue search. */
export const hasCatalogueParams = (params: URLSearchParams) =>
  PARAM_NAMES.some((name) => params.has(name));

/** Reads a catalogue URL. Missing, invalid or out-of-mode values fall back to defaults. */
export function parseCatalogueSearch(
  params: URLSearchParams,
  { allowProtonFilters }: CatalogueUrlOptions
): CatalogueUrlState {
  const mode: CatalogueMode =
    params.get(PARAMS.mode) === "classics" ? "classics" : "modern";
  const isModern = mode === "modern";

  const sortEntry = Object.entries(SORT_SLUGS).find(
    ([, slug]) => slug === params.get(PARAMS.sort)
  );
  const [sortBy, sortOrder] = sortEntry
    ? (sortEntry[0].split(":") as [
        CatalogueSearchPayload["sortBy"],
        CatalogueSearchPayload["sortOrder"],
      ])
    : [catalogueDefaultFilters.sortBy, catalogueDefaultFilters.sortOrder];

  const protonTier = PROTON_TIERS.indexOf(
    params.get(PARAMS.proton) as (typeof PROTON_TIERS)[number]
  );

  const page = Number.parseInt(params.get(PARAMS.page) ?? "", 10);

  return {
    mode,
    page: Number.isInteger(page) && page > 0 ? page : 1,
    filters: {
      ...catalogueDefaultFilters,
      title: (params.get(PARAMS.title) ?? "").slice(0, MAX_TITLE_LENGTH),
      sortBy,
      sortOrder,
      genres: readList(params, PARAMS.genres),
      developers: readList(params, PARAMS.developers),
      publishers: readList(params, PARAMS.publishers),
      downloadSourceFingerprints: readList(
        params,
        PARAMS.downloadSourceFingerprints
      ),
      tags: isModern
        ? unique(
            readList(params, PARAMS.tags)
              .map((tag) => Number(tag))
              .filter((tag) => Number.isInteger(tag))
          )
        : [],
      releaseYear: isModern
        ? parseReleaseYear(params.get(PARAMS.releaseYear))
        : undefined,
      protondbSupportBadges:
        isModern && allowProtonFilters && protonTier >= 0
          ? [...PROTON_TIERS.slice(protonTier)]
          : [],
      deckCompatibility:
        isModern && allowProtonFilters && params.get(PARAMS.deck) === "1"
          ? [...DECK_COMPATIBLE]
          : [],
      platforms: isModern ? [] : readList(params, PARAMS.platforms),
      recompilation:
        !isModern && params.get(PARAMS.recompilation) === "1"
          ? "has"
          : undefined,
    },
  };
}

/**
 * Writes the search as a query string (no "?"). Defaults are left out, so the
 * plain catalogue is just /catalogue.
 */
export function buildCatalogueSearch({
  filters,
  page,
  mode,
}: CatalogueUrlState): string {
  const params = new URLSearchParams();
  const appendAll = (name: string, values: readonly (string | number)[]) =>
    values.forEach((value) => params.append(name, String(value)));

  if (filters.title) params.set(PARAMS.title, filters.title);
  if (mode === "classics") params.set(PARAMS.mode, "classics");

  const sortSlug = SORT_SLUGS[`${filters.sortBy}:${filters.sortOrder}`];
  if (sortSlug) params.set(PARAMS.sort, sortSlug);

  appendAll(PARAMS.platforms, filters.platforms ?? []);
  appendAll(PARAMS.genres, filters.genres);
  appendAll(PARAMS.tags, filters.tags);
  appendAll(PARAMS.developers, filters.developers);
  appendAll(PARAMS.publishers, filters.publishers);
  appendAll(
    PARAMS.downloadSourceFingerprints,
    filters.downloadSourceFingerprints
  );

  const { gte, lte } = filters.releaseYear ?? {};
  if (gte !== undefined || lte !== undefined) {
    params.set(PARAMS.releaseYear, `${gte ?? ""}-${lte ?? ""}`);
  }

  const lowestProtonTier = PROTON_TIERS.find((tier) =>
    filters.protondbSupportBadges.includes(tier)
  );
  if (lowestProtonTier) params.set(PARAMS.proton, lowestProtonTier);
  if (filters.deckCompatibility.length > 0) params.set(PARAMS.deck, "1");

  if (filters.recompilation === "has") params.set(PARAMS.recompilation, "1");
  if (page > 1) params.set(PARAMS.page, String(page));

  return params.toString();
}

/** The same query string without its page, to tell page turns from filter changes. */
export const withoutPage = (search: string) => {
  const params = new URLSearchParams(search);
  params.delete(PARAMS.page);
  return params.toString();
};
