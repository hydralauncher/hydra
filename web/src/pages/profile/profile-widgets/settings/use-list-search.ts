import { useRef, useState } from "react";

import { matchesSearch, toSearchText } from "../search-text";

export function useListSearch() {
  const [query, setQuery] = useState("");
  const inputRef = useRef<HTMLInputElement>(null);
  const needle = toSearchText(query);

  const clear = () => {
    setQuery("");
    inputRef.current?.focus();
  };

  return {
    query,
    setQuery,
    inputRef,
    clear,
    isSearching: needle !== "",
    matches: (...texts: (string | null | undefined)[]) =>
      matchesSearch(needle, texts),
  };
}

export type ListSearchState = ReturnType<typeof useListSearch>;
