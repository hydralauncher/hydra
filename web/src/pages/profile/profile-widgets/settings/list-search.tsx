import { SearchIcon } from "@primer/octicons-react";
import type { ListSearchState } from "./use-list-search";
import "./game-picker.scss";

interface ListSearchProps {
  search: ListSearchState;
  label: string;
}

export function ListSearch({ search, label }: Readonly<ListSearchProps>) {
  return (
    <label className="game-picker__search">
      <SearchIcon size={16} />
      <input
        ref={search.inputRef}
        type="text"
        spellCheck={false}
        value={search.query}
        placeholder={label}
        aria-label={label}
        onChange={(event) => search.setQuery(event.target.value)}
      />
    </label>
  );
}
