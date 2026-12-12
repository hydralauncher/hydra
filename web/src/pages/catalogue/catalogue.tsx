import type {
  CatalogueSearchPayload,
  CatalogueSearchResult,
  DownloadSource,
} from "@types";

import {
  useAppDispatch,
  useAppSelector,
  useFeature,
  useFormat,
} from "@renderer/hooks";
import {
  lazy,
  Suspense,
  useDeferredValue,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";

import "./catalogue.scss";

import { Button } from "@renderer/components/button/button";
import { SelectField } from "@renderer/components/select-field/select-field";
import { setFilters, setPage } from "@renderer/features";
import { useCatalogue } from "@renderer/hooks/use-catalogue";
import { useDocumentTitle } from "@renderer/hooks/use-document-title";
import { useLaunchboxFilters } from "@renderer/hooks/use-launchbox-filters";
import { logger } from "@renderer/logger";
import { ChevronDownIcon, FilterIcon } from "@primer/octicons-react";
import { debounce } from "lodash-es";
import { useTranslation } from "react-i18next";
import { useLocation } from "react-router";
import Skeleton, { SkeletonTheme } from "react-loading-skeleton";
import cn from "classnames";
import { CatalogueModeToggle } from "./catalogue-mode-toggle";
// Imported directly: as a lazy chunk it popped in above the other filters.
import { ReleaseYearSection } from "./release-year-section";
import {
  RECOMPILATION_FILTER_COLOR,
  RecompilationFilterToggle,
} from "./recompilation-filter-toggle";
import { getClassicsPlatformGroup } from "./classics-platform-group";
import { FilterItem } from "./filter-item";
import { FilterSection } from "./filter-section";
import { GameItem } from "./game-item";
import { GameItemClassics } from "./game-item-classics";
import { platformLabel } from "./platform-label";
import { Pagination } from "./pagination";
import { buildCatalogueSearch } from "./catalogue-url";
import { useCatalogueUrlState } from "./use-catalogue-url-state";

import { bridge } from "@renderer/platform";
const ProtonCompatibilitySection = lazy(async () => {
  const mod = await import("./proton-compatibility-section");
  return { default: mod.ProtonCompatibilitySection };
});

const MIN_RELEASE_YEAR = 1970;

type CompatibilityThreshold<Value extends string> = {
  value: string;
  labelKey: string;
  values: Value[];
  color?: string;
};

const filterCategoryColors = {
  genres: "hsl(262deg 50% 47%)",
  tags: "hsl(95deg 50% 20%)",
  downloadSourceFingerprints: "hsl(27deg 50% 40%)",
  developers: "hsl(340deg 50% 46%)",
  publishers: "hsl(200deg 50% 30%)",
  protondbSupportBadges: "#F50057",
  deckCompatibility: "#F50057",
  releaseYear: "hsl(38deg 50% 40%)",
  platforms: "hsl(170deg 50% 36%)",
};

const classicsPlatformGroups = [
  { label: "Sony", value: "sony" },
  { label: "Nintendo", value: "nintendo" },
  { label: "Other", value: "other" },
] as const;

const PAGE_SIZE = 30;

const clearAllCategoryFilters = {
  genres: [],
  tags: [],
  downloadSourceFingerprints: [],
  developers: [],
  publishers: [],
  protondbSupportBadges: [],
  deckCompatibility: [],
  releaseYear: undefined,
  platforms: [],
  recompilation: undefined,
};

const sortValues = [
  "popularity:desc",
  "releaseDate:desc",
  "releaseDate:asc",
  "alphabetical:asc",
  "alphabetical:desc",
  "hydraScore:desc",
  "hydraScore:asc",
] as const;

type CatalogueSortValue = (typeof sortValues)[number];

const protonCompatibilityThresholds: CompatibilityThreshold<
  CatalogueSearchPayload["protondbSupportBadges"][number]
>[] = [
  {
    value: "silver_plus",
    labelKey: "protondb_silver_plus",
    values: ["silver", "gold", "platinum"],
    color: "rgb(166, 166, 166)",
  },
  {
    value: "gold_plus",
    labelKey: "protondb_gold_plus",
    values: ["gold", "platinum"],
    color: "rgb(207, 181, 59)",
  },
  {
    value: "platinum_only",
    labelKey: "protondb_platinum_only",
    values: ["platinum"],
    color: "rgb(180, 199, 220)",
  },
];

const areSameValues = (first: string[], second: string[]) =>
  first.length === second.length &&
  first.every((item) => second.includes(item));

export default function Catalogue() {
  const requestSequenceRef = useRef(0);
  const hasResultsRef = useRef(false);
  const filtersPanelId = useId();
  const location = useLocation();

  const shouldShowProtonFeatures = bridge.platform === "linux";
  useCatalogueUrlState({ allowProtonFilters: shouldShowProtonFeatures });

  const { steamDevelopers, steamPublishers, downloadSources, loadingLists } =
    useCatalogue();

  const { steamGenres, steamUserTags, filters, page, mode } = useAppSelector(
    (state) => state.catalogueSearch
  );
  const launchboxFilters = useLaunchboxFilters(mode === "classics");
  const deferredTitleFilter = useDeferredValue(filters.title);

  const effectiveFilters = useMemo(() => {
    return {
      ...filters,
      title: deferredTitleFilter,
    };
  }, [filters, deferredTitleFilter]);

  const [isLoading, setIsLoading] = useState(true);
  const [searchFailed, setSearchFailed] = useState(false);
  const [retry, setRetry] = useState(0);

  const [results, setResults] = useState<CatalogueSearchResult[]>([]);
  const [resultsPage, setResultsPage] = useState(page);
  const [resultsTitle, setResultsTitle] = useState(effectiveFilters.title);
  const [resultsMode, setResultsMode] = useState(mode);

  const [itemsCount, setItemsCount] = useState(0);

  const { isFeatureEnabled, Feature } = useFeature();
  const isRecompilationsEnabled = isFeatureEnabled(Feature.Recompilations);

  const { formatNumber } = useFormat();

  const dispatch = useAppDispatch();

  const { t, i18n } = useTranslation("catalogue");

  useDocumentTitle(t("catalogue", { ns: "sidebar" }));

  // Only used where the filters fold above the results (narrow pages).
  const [isFiltersOpen, setIsFiltersOpen] = useState(false);

  const debouncedSearch = useRef(
    debounce(
      async (
        filters: CatalogueSearchPayload,
        downloadSources: DownloadSource[],
        page: number,
        requestId: number,
        mode: "modern" | "classics"
      ) => {
        const { platforms, ...restFilters } = filters;
        const baseRequest = {
          ...restFilters,
          take: PAGE_SIZE,
          skip: (page - 1) * PAGE_SIZE,
          downloadSourceIds: downloadSources.map(
            (downloadSource) => downloadSource.id
          ),
        };

        const requestData =
          mode === "classics"
            ? {
                ...baseRequest,
                shops: ["launchbox"],
                platforms: platforms ?? [],
              }
            : baseRequest;

        try {
          const response = await bridge.hydraApi.post<{
            edges: CatalogueSearchResult[];
            count: number;
          }>("/catalogue/search", {
            data: requestData,
            needsAuth: false,
          });

          if (requestId !== requestSequenceRef.current) return;

          hasResultsRef.current = response.edges.length > 0;
          setResults(response.edges);
          setResultsPage(page);
          setResultsTitle(filters.title);
          setResultsMode(mode);
          setItemsCount(response.count);
          setIsLoading(false);
        } catch (error) {
          if (requestId !== requestSequenceRef.current) return;

          logger.error("Failed to load catalogue results", error);
          setSearchFailed(true);
          setIsLoading(false);
        }
      },
      500
    )
  ).current;

  const decodeHTML = (s: string) =>
    s.replaceAll("&amp;", "&").replaceAll("&lt;", "<").replaceAll("&gt;", ">");

  const isModeTransitioning = resultsMode !== mode;
  const isPageTransitioning =
    resultsPage !== page || resultsTitle !== effectiveFilters.title;
  const showError =
    searchFailed &&
    (isModeTransitioning || isPageTransitioning || !results.length);
  const showSkeleton =
    !showError && (isLoading || isModeTransitioning || isPageTransitioning);

  useLayoutEffect(() => {
    const requestId = ++requestSequenceRef.current;

    setSearchFailed(false);
    setIsLoading(!hasResultsRef.current);

    debouncedSearch(effectiveFilters, downloadSources, page, requestId, mode);

    return () => {
      requestSequenceRef.current++;
      debouncedSearch.cancel();
    };
  }, [effectiveFilters, downloadSources, page, debouncedSearch, mode, retry]);

  const language = i18n.language.split("-")[0];

  const steamGenresMapping = useMemo<Record<string, string>>(() => {
    if (!steamGenres[language]) return {};

    return steamGenres[language].reduce((prev, genre, index) => {
      prev[genre] = steamGenres["en"][index];
      return prev;
    }, {});
  }, [steamGenres, language]);

  const steamGenresFilterItems = useMemo(() => {
    return Object.entries(steamGenresMapping)
      .sort(([keyA], [keyB]) => keyA.localeCompare(keyB))
      .map(([key, value]) => ({
        label: key,
        value: value,
        checked: filters.genres.includes(value),
      }));
  }, [steamGenresMapping, filters.genres]);

  const steamUserTagsFilterItems = useMemo(() => {
    if (!steamUserTags[language]) return [];

    return Object.entries(steamUserTags[language])
      .sort(([keyA], [keyB]) => keyA.localeCompare(keyB))
      .map(([key, value]) => ({
        label: key,
        value: value,
        checked: filters.tags.includes(value),
      }));
  }, [steamUserTags, filters.tags, language]);

  const classicsPlatforms = useMemo(
    () => filters.platforms ?? [],
    [filters.platforms]
  );

  const classicsFilterSections = useMemo(() => {
    return [
      {
        title: t("platforms"),
        key: "platforms" as const,
        items: launchboxFilters.platforms.map((platform) => ({
          label: platformLabel(platform.name),
          value: platform.key,
          checked: classicsPlatforms.includes(platform.key),
          group: getClassicsPlatformGroup(platform.name),
        })),
      },
      {
        title: t("genres"),
        key: "genres" as const,
        items: launchboxFilters.genres.map((genre) => ({
          label: genre,
          value: genre,
          checked: filters.genres.includes(genre),
        })),
      },
      {
        title: t("developers"),
        key: "developers" as const,
        items: launchboxFilters.developers.map((developer) => ({
          label: developer,
          value: developer,
          checked: filters.developers.includes(developer),
        })),
      },
      {
        title: t("publishers"),
        key: "publishers" as const,
        items: launchboxFilters.publishers.map((publisher) => ({
          label: decodeHTML(publisher),
          value: publisher,
          checked: filters.publishers.includes(publisher),
        })),
      },
      {
        title: t("download_sources"),
        key: "downloadSourceFingerprints" as const,
        items: downloadSources
          .filter((source) => source.fingerprint)
          .map((source) => ({
            label: source.name,
            value: source.fingerprint!,
            checked: filters.downloadSourceFingerprints.includes(
              source.fingerprint!
            ),
          })),
      },
    ];
  }, [
    launchboxFilters,
    filters.genres,
    filters.developers,
    filters.publishers,
    filters.downloadSourceFingerprints,
    downloadSources,
    classicsPlatforms,
    t,
  ]);

  const classicsGroupedFilters = useMemo(() => {
    return [
      ...(filters.recompilation
        ? [
            {
              label: t("recompilations_filter"),
              filterType: t("recompilations_filter"),
              orbColor: RECOMPILATION_FILTER_COLOR,
              key: "recompilation",
              value: "toggle",
            },
          ]
        : []),
      ...classicsPlatforms.map((platform) => ({
        label: platformLabel(
          launchboxFilters.platforms.find((p) => p.key === platform)?.name ??
            platform
        ),
        filterType: t("platforms"),
        orbColor: filterCategoryColors.platforms,
        key: "platforms",
        value: platform,
      })),
      ...filters.genres.map((genre) => ({
        label: genre,
        filterType: t("genres"),
        orbColor: filterCategoryColors.genres,
        key: "genres",
        value: genre,
      })),
      ...filters.developers.map((developer) => ({
        label: developer,
        filterType: t("developers"),
        orbColor: filterCategoryColors.developers,
        key: "developers",
        value: developer,
      })),
      ...filters.publishers.map((publisher) => ({
        label: decodeHTML(publisher),
        filterType: t("publishers"),
        orbColor: filterCategoryColors.publishers,
        key: "publishers",
        value: publisher,
      })),
      ...filters.downloadSourceFingerprints.map((fingerprint) => ({
        label: downloadSources.find(
          (source) => source.fingerprint === fingerprint
        )?.name as string,
        filterType: t("download_sources"),
        orbColor: filterCategoryColors.downloadSourceFingerprints,
        key: "downloadSourceFingerprints",
        value: fingerprint,
      })),
    ];
  }, [
    filters.recompilation,
    classicsPlatforms,
    filters.genres,
    filters.developers,
    filters.publishers,
    filters.downloadSourceFingerprints,
    downloadSources,
    launchboxFilters.platforms,
    t,
  ]);

  const groupedFilters = useMemo(() => {
    const protonThreshold = protonCompatibilityThresholds.find((threshold) =>
      areSameValues(threshold.values, filters.protondbSupportBadges)
    );
    const deckCompatible = areSameValues(filters.deckCompatibility, [
      "playable",
      "verified",
    ]);

    return [
      ...filters.genres.map((genre) => ({
        label: Object.keys(steamGenresMapping).find(
          (key) => steamGenresMapping[key] === genre
        ) as string,
        filterType: t("genres"),
        orbColor: filterCategoryColors.genres,
        key: "genres",
        value: genre,
      })),

      ...filters.tags.map((tag) => {
        const tagsForLanguage = steamUserTags[language] ?? {};
        return {
          label: Object.keys(tagsForLanguage).find(
            (key) => tagsForLanguage[key] === tag
          ),
          filterType: t("tags"),
          orbColor: filterCategoryColors.tags,
          key: "tags",
          value: tag,
        };
      }),

      ...filters.downloadSourceFingerprints.map((fingerprint) => ({
        label: downloadSources.find(
          (source) => source.fingerprint === fingerprint
        )?.name as string,
        filterType: t("download_sources"),
        orbColor: filterCategoryColors.downloadSourceFingerprints,
        key: "downloadSourceFingerprints",
        value: fingerprint,
      })),

      ...filters.developers.map((developer) => ({
        label: developer,
        filterType: t("developers"),
        orbColor: filterCategoryColors.developers,
        key: "developers",
        value: developer,
      })),

      ...filters.publishers.map((publisher) => ({
        label: decodeHTML(publisher),
        filterType: t("publishers"),
        orbColor: filterCategoryColors.publishers,
        key: "publishers",
        value: publisher,
      })),

      ...(shouldShowProtonFeatures &&
      protonThreshold &&
      protonThreshold.values.length
        ? [
            {
              label: t(protonThreshold.labelKey),
              filterType: t("protondb"),
              orbColor: filterCategoryColors.protondbSupportBadges,
              key: "protondbSupportBadges",
              value: "threshold",
            },
          ]
        : []),

      ...(shouldShowProtonFeatures && deckCompatible
        ? [
            {
              label: t("steam_deck_compatible"),
              filterType: t("steam_deck_minimum"),
              orbColor: filterCategoryColors.deckCompatibility,
              key: "deckCompatibility",
              value: "threshold",
            },
          ]
        : []),

      ...(filters.releaseYear
        ? [
            {
              label: `${filters.releaseYear.gte ?? MIN_RELEASE_YEAR} – ${filters.releaseYear.lte ?? new Date().getFullYear()}`,
              filterType: t("release_year"),
              orbColor: filterCategoryColors.releaseYear,
              key: "releaseYear",
              value: "range",
            },
          ]
        : []),
    ];
  }, [
    filters,
    steamUserTags,
    downloadSources,
    steamGenresMapping,
    language,
    shouldShowProtonFeatures,
    t,
  ]);

  const filterSections = useMemo(() => {
    return [
      {
        title: t("genres"),
        items: steamGenresFilterItems,
        key: "genres",
        isLoading: !steamGenres[language],
      },
      {
        title: t("tags"),
        items: steamUserTagsFilterItems,
        key: "tags",
        isLoading: !steamUserTags[language],
      },
      {
        title: t("download_sources"),
        items: downloadSources
          .filter((source) => source.fingerprint)
          .map((source) => ({
            label: source.name,
            value: source.fingerprint!,
            checked: filters.downloadSourceFingerprints.includes(
              source.fingerprint!
            ),
          })),
        key: "downloadSourceFingerprints",
        isLoading: loadingLists.downloadSources,
      },
      {
        title: t("developers"),
        items: steamDevelopers.map((developer) => ({
          label: developer,
          value: developer,
          checked: filters.developers.includes(developer),
        })),
        key: "developers",
        isLoading: loadingLists.developers,
      },
      {
        title: t("publishers"),
        items: steamPublishers.map((publisher) => ({
          label: decodeHTML(publisher),
          value: publisher,
          checked: filters.publishers.includes(publisher),
        })),
        key: "publishers",
        isLoading: loadingLists.publishers,
      },
    ];
  }, [
    language,
    loadingLists.developers,
    loadingLists.downloadSources,
    loadingLists.publishers,
    steamGenres,
    steamUserTags,
    downloadSources,
    filters.developers,
    filters.downloadSourceFingerprints,
    filters.publishers,
    steamDevelopers,
    steamGenresFilterItems,
    steamPublishers,
    steamUserTagsFilterItems,
    t,
  ]);

  const activeGroupedFilters =
    mode === "classics" ? classicsGroupedFilters : groupedFilters;
  const selectedFiltersCount = activeGroupedFilters.length;

  const sortOptions = useMemo(
    () => [
      {
        key: "popularity:desc",
        value: "popularity:desc",
        label: t("sort_popularity"),
      },
      {
        key: "releaseDate:desc",
        value: "releaseDate:desc",
        label: t("sort_newest"),
      },
      {
        key: "releaseDate:asc",
        value: "releaseDate:asc",
        label: t("sort_oldest"),
      },
      {
        key: "alphabetical:asc",
        value: "alphabetical:asc",
        label: t("sort_title_asc"),
      },
      {
        key: "alphabetical:desc",
        value: "alphabetical:desc",
        label: t("sort_title_desc"),
      },
      {
        key: "hydraScore:desc",
        value: "hydraScore:desc",
        label: t("sort_highest_rating"),
      },
      {
        key: "hydraScore:asc",
        value: "hydraScore:asc",
        label: t("sort_lowest_rating"),
      },
    ],
    [t]
  );

  const selectedSortValue = `${filters.sortBy}:${filters.sortOrder}`;

  const protonThresholdValue =
    protonCompatibilityThresholds.find((threshold) =>
      areSameValues(threshold.values, filters.protondbSupportBadges)
    )?.value ?? "";
  const isDeckCompatible = areSameValues(filters.deckCompatibility, [
    "playable",
    "verified",
  ]);

  const getPageHref = (pageNumber: number) => {
    const search = buildCatalogueSearch({ filters, mode, page: pageNumber });
    return search ? `${location.pathname}?${search}` : location.pathname;
  };

  const filtersLabel = t("filters", { ns: "library" });

  return (
    <div className="catalogue">
      <header className="catalogue__header">
        <div className="catalogue__header-row">
          <div className="catalogue__heading">
            <h1 className="catalogue__title">
              {t("catalogue", { ns: "sidebar" })}
            </h1>
            {!isLoading && !isModeTransitioning && !showError && (
              <span className="catalogue__result-count">
                {t("result_count", {
                  resultCount: formatNumber(itemsCount),
                })}
              </span>
            )}
          </div>

          <div className="catalogue__sort-inline">
            <SelectField
              theme="dark"
              label={t("sort_by")}
              className="catalogue__sort-select"
              value={
                sortValues.includes(selectedSortValue as CatalogueSortValue)
                  ? selectedSortValue
                  : "popularity:desc"
              }
              options={sortOptions}
              onChange={(event) => {
                const [sortBy, sortOrder] = event.target.value.split(":") as [
                  CatalogueSearchPayload["sortBy"],
                  CatalogueSearchPayload["sortOrder"],
                ];

                dispatch(setFilters({ sortBy, sortOrder }));
              }}
            />
          </div>
        </div>

        {selectedFiltersCount === 0 && (
          <p className="catalogue__filters-hint">{t("filters_sidebar_hint")}</p>
        )}

        {selectedFiltersCount > 0 && (
          <div className="catalogue__header-row catalogue__header-row--filters">
            <span className="catalogue__active-filters-label">
              {t("active_filters")}
            </span>

            <div className="catalogue__filters-wrapper">
              <ul className="catalogue__filters-list">
                {activeGroupedFilters.map((filter) => (
                  <li key={`${filter.key}-${filter.value}`}>
                    <FilterItem
                      filter={filter.label ?? ""}
                      filterType={filter.filterType}
                      orbColor={filter.orbColor}
                      onRemove={() => {
                        if (filter.value === "range") {
                          dispatch(setFilters({ releaseYear: undefined }));
                          return;
                        }

                        if (filter.key === "recompilation") {
                          dispatch(setFilters({ [filter.key]: undefined }));
                          return;
                        }

                        if (filter.value === "threshold") {
                          dispatch(setFilters({ [filter.key]: [] }));
                          return;
                        }

                        const currentValues =
                          (filters[filter.key] as
                            (string | number)[] | undefined) ?? [];

                        dispatch(
                          setFilters({
                            [filter.key]: currentValues.filter(
                              (item) => item !== filter.value
                            ),
                          })
                        );
                      }}
                    />
                  </li>
                ))}
              </ul>
            </div>

            <Button
              data-track="catalogue_clear_filters"
              type="button"
              theme="outline"
              className="catalogue__clear-all-button"
              onClick={() => dispatch(setFilters(clearAllCategoryFilters))}
            >
              {t("clear_filters", {
                filterCount: formatNumber(selectedFiltersCount),
              })}
            </Button>
          </div>
        )}
      </header>

      <div className="catalogue__content">
        <aside
          className="catalogue__filters-container"
          aria-label={filtersLabel}
        >
          <button
            data-track="catalogue_filters"
            type="button"
            className="catalogue__filters-toggle"
            aria-expanded={isFiltersOpen}
            aria-controls={filtersPanelId}
            onClick={() => setIsFiltersOpen((open) => !open)}
          >
            <FilterIcon size={16} />
            <span>{filtersLabel}</span>
            {selectedFiltersCount > 0 && (
              <span className="catalogue__filters-toggle-count">
                {formatNumber(selectedFiltersCount)}
              </span>
            )}
            <ChevronDownIcon
              className={cn("catalogue__filters-toggle-chevron", {
                "catalogue__filters-toggle-chevron--open": isFiltersOpen,
              })}
            />
          </button>

          <div
            id={filtersPanelId}
            className={cn("catalogue__filters-sections", {
              "catalogue__filters-sections--open": isFiltersOpen,
            })}
          >
            <CatalogueModeToggle />

            {mode === "classics" && isRecompilationsEnabled && (
              <RecompilationFilterToggle
                checked={filters.recompilation === "has"}
                onChange={(checked) =>
                  dispatch(
                    setFilters({ recompilation: checked ? "has" : undefined })
                  )
                }
              />
            )}

            {mode === "modern" && shouldShowProtonFeatures && (
              <Suspense fallback={null}>
                <ProtonCompatibilitySection
                  title={t("protondb")}
                  protonSliderLabel={t("protondb_minimum")}
                  deckSliderLabel={t("steam_deck_minimum")}
                  protonOptions={protonCompatibilityThresholds.map(
                    (threshold) => ({
                      value: threshold.value,
                      label: t(threshold.labelKey),
                      color: threshold.color,
                    })
                  )}
                  protonValue={protonThresholdValue}
                  deckChecked={isDeckCompatible}
                  deckLabel={t("steam_deck_compatible")}
                  color={filterCategoryColors.protondbSupportBadges}
                  onProtonChange={(value) => {
                    const nextThreshold = protonCompatibilityThresholds.find(
                      (threshold) => threshold.value === value
                    );

                    dispatch(
                      setFilters({
                        protondbSupportBadges: nextThreshold
                          ? [...nextThreshold.values]
                          : [],
                      })
                    );
                  }}
                  onDeckChange={(checked) => {
                    dispatch(
                      setFilters({
                        deckCompatibility: checked
                          ? ["playable", "verified"]
                          : [],
                      })
                    );
                  }}
                />
              </Suspense>
            )}

            {mode === "modern" && (
              <ReleaseYearSection
                title={t("release_year")}
                color={filterCategoryColors.releaseYear}
                value={filters.releaseYear}
                onChange={(value) =>
                  dispatch(setFilters({ releaseYear: value }))
                }
              />
            )}

            {mode === "modern" &&
              filterSections.map((section) => (
                <FilterSection
                  key={section.key}
                  title={section.title}
                  onClear={() => dispatch(setFilters({ [section.key]: [] }))}
                  color={filterCategoryColors[section.key]}
                  onSelect={(value) => {
                    if (filters[section.key].includes(value)) {
                      dispatch(
                        setFilters({
                          [section.key]: filters[
                            section.key as
                              | "genres"
                              | "tags"
                              | "downloadSourceFingerprints"
                              | "developers"
                              | "publishers"
                              | "protondbSupportBadges"
                              | "deckCompatibility"
                          ].filter((item) => item !== value),
                        })
                      );
                    } else {
                      dispatch(
                        setFilters({
                          [section.key]: [...filters[section.key], value],
                        })
                      );
                    }
                  }}
                  items={section.items}
                  isLoading={section.isLoading}
                />
              ))}

            {mode === "classics" &&
              classicsFilterSections.map((section) => {
                const currentValues =
                  section.key === "platforms"
                    ? classicsPlatforms
                    : (filters[section.key] as string[]);

                return (
                  <FilterSection
                    key={section.key}
                    title={section.title}
                    onClear={() => dispatch(setFilters({ [section.key]: [] }))}
                    color={filterCategoryColors[section.key]}
                    onSelect={(value) => {
                      const stringValue = String(value);
                      const next = currentValues.includes(stringValue)
                        ? currentValues.filter((item) => item !== stringValue)
                        : [...currentValues, stringValue];

                      dispatch(setFilters({ [section.key]: next }));
                    }}
                    items={section.items}
                    groups={
                      section.key === "platforms"
                        ? classicsPlatformGroups
                        : undefined
                    }
                  />
                );
              })}
          </div>
        </aside>

        <div
          className={cn("catalogue__games-container", {
            "catalogue__games-container--classics": mode === "classics",
          })}
        >
          {showError ? (
            <div className="catalogue__load-error" role="alert">
              <span>{t("page_load_failed")}</span>
              <Button
                theme="outline"
                onClick={() => setRetry((value) => value + 1)}
              >
                {t("retry_page")}
              </Button>
            </div>
          ) : showSkeleton ? (
            <SkeletonTheme baseColor="#1c1c1c" highlightColor="#444">
              {Array.from({ length: PAGE_SIZE }).map((_, i) => (
                <Skeleton
                  key={i}
                  className={cn("catalogue__skeleton", {
                    "catalogue__skeleton--classics": mode === "classics",
                  })}
                />
              ))}
            </SkeletonTheme>
          ) : mode === "classics" ? (
            results.map((game) => (
              <GameItemClassics
                key={game.id}
                game={game}
                showRecompilationBadge={isRecompilationsEnabled}
              />
            ))
          ) : (
            results.map((game) => <GameItem key={game.id} game={game} />)
          )}

          <div className="catalogue__pagination-container">
            {/* Page turns push a URL, and the app scrolls to the top on those. */}
            <Pagination
              page={page}
              totalPages={Math.ceil(itemsCount / PAGE_SIZE)}
              getPageHref={getPageHref}
              onPageChange={(page) => dispatch(setPage(page))}
            />
          </div>
        </div>
      </div>
    </div>
  );
}
