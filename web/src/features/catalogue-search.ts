import { createSlice } from "@reduxjs/toolkit";
import type { PayloadAction } from "@reduxjs/toolkit";

import type { CatalogueSearchPayload } from "@types";

export type CatalogueMode = "modern" | "classics";

export interface CatalogueSearchState {
  filters: CatalogueSearchPayload;
  page: number;
  steamUserTags: Record<string, Record<string, number>>;
  steamGenres: Record<string, string[]>;
  mode: CatalogueMode;
}

export const catalogueDefaultFilters: CatalogueSearchPayload = {
  title: "",
  sortBy: "popularity",
  sortOrder: "desc",
  downloadSourceFingerprints: [],
  tags: [],
  publishers: [],
  genres: [],
  developers: [],
  protondbSupportBadges: [],
  deckCompatibility: [],
  platforms: [],
};

const initialState: CatalogueSearchState = {
  filters: catalogueDefaultFilters,
  steamUserTags: {},
  steamGenres: {},
  page: 1,
  mode: "modern",
};

export const catalogueSearchSlice = createSlice({
  name: "catalogueSearch",
  initialState,
  reducers: {
    setFilters: (
      state,
      action: PayloadAction<Partial<CatalogueSearchPayload>>
    ) => {
      state.filters = { ...state.filters, ...action.payload };
      state.page = initialState.page;
    },
    clearFilters: (state) => {
      state.filters = initialState.filters;
      state.page = initialState.page;
    },
    /** Replaces the whole search at once (the page's URL was opened or changed). */
    setSearchState: (
      state,
      action: PayloadAction<
        Pick<CatalogueSearchState, "filters" | "page" | "mode">
      >
    ) => {
      state.filters = action.payload.filters;
      state.page = action.payload.page;
      state.mode = action.payload.mode;
    },
    setPage: (state, action: PayloadAction<number>) => {
      state.page = action.payload;
    },
    clearPage: (state) => {
      state.page = initialState.page;
    },
    setTags: (
      state,
      action: PayloadAction<Record<string, Record<string, number>>>
    ) => {
      state.steamUserTags = action.payload;
    },
    setGenres: (state, action: PayloadAction<Record<string, string[]>>) => {
      state.steamGenres = action.payload;
    },
    setMode: (state, action: PayloadAction<CatalogueMode>) => {
      state.mode = action.payload;
      state.page = initialState.page;
      state.filters = {
        ...state.filters,
        tags: [],
        genres: [],
        developers: [],
        publishers: [],
        downloadSourceFingerprints: [],
        protondbSupportBadges: [],
        deckCompatibility: [],
        releaseYear: undefined,
        platforms: [],
        recompilation: undefined,
      };
    },
  },
});

export const {
  setFilters,
  clearFilters,
  setSearchState,
  setPage,
  clearPage,
  setTags,
  setGenres,
  setMode,
} = catalogueSearchSlice.actions;
