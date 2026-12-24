export type LibraryShow =
  "all" | "favorites" | "hidden" | `collection:${string}`;

export type LibraryStore = "hydra" | "steam" | "epic" | "classics";

export interface LibraryFilters {
  search: string;
  show: LibraryShow;
  store: LibraryStore | null;
  onlyCompleted: boolean;
}

export const DEFAULT_LIBRARY_FILTERS: LibraryFilters = {
  search: "",
  show: "all",
  store: null,
  onlyCompleted: false,
};

export type ReviewStars = "all" | "5" | "4" | "low";
