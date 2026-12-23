import { useRef, useState } from "react";

const searchable = (text: string) =>
  text
    .replace(/[™®©]/g, "")
    .replace(/[‘’]/g, "'")
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase();

export function useListSearch() {
  const [query, setQuery] = useState("");
  const inputRef = useRef<HTMLInputElement>(null);
  const needle = searchable(query).trim();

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
    matches: (text: string) => searchable(text).includes(needle),
  };
}

export type ListSearchState = ReturnType<typeof useListSearch>;
