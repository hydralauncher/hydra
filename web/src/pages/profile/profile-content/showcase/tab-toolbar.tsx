import { useRef } from "react";
import type { KeyboardEvent, ReactNode } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { SearchIcon, XIcon } from "@primer/octicons-react";
import "./tab-toolbar.scss";

interface TabToolbarSearch {
  value: string;
  placeholder: string;
  isDisabled?: boolean;
  onChange: (value: string) => void;
}

interface TabToolbarProps {
  search?: TabToolbarSearch;
  chips?: ReactNode;
  children: ReactNode;
}

export function ToolbarSearch({
  value,
  placeholder,
  isDisabled = false,
  onChange,
}: Readonly<TabToolbarSearch>) {
  const { t } = useTranslation("user_profile");
  const inputRef = useRef<HTMLInputElement>(null);

  const clear = () => {
    onChange("");
    inputRef.current?.focus();
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key !== "Escape") return;
    event.preventDefault();
    if (value) onChange("");
    else event.currentTarget.blur();
  };

  return (
    <label
      className={cn("showcase-toolbar__search", {
        "showcase-toolbar__search--disabled": isDisabled,
      })}
    >
      <SearchIcon size={16} />
      <input
        ref={inputRef}
        type="text"
        spellCheck={false}
        className="showcase-toolbar__input"
        value={value}
        placeholder={placeholder}
        aria-label={placeholder}
        disabled={isDisabled}
        onChange={(event) => onChange(event.target.value)}
        onKeyDown={handleKeyDown}
      />
      {value && !isDisabled && (
        <button
          type="button"
          className="showcase-toolbar__clear"
          title={t("widget_empty_search_clear")}
          aria-label={t("widget_empty_search_clear")}
          onClick={clear}
        >
          <XIcon size={16} />
        </button>
      )}
    </label>
  );
}

export function TabToolbar({
  search,
  chips,
  children,
}: Readonly<TabToolbarProps>) {
  return (
    <div className="showcase-toolbar">
      {search && <ToolbarSearch {...search} />}
      {chips}
      <div className="showcase-toolbar__actions">{children}</div>
    </div>
  );
}

interface TabToolbarFilterProps {
  label: string;
  onRemove: () => void;
}

export function TabToolbarFilter({
  label,
  onRemove,
}: Readonly<TabToolbarFilterProps>) {
  const { t } = useTranslation("user_profile");
  const removeLabel = t("filter_remove", { name: label });

  return (
    <span className="showcase-toolbar__filter">
      <span className="showcase-toolbar__filter-label" title={label}>
        {label}
      </span>
      <button
        type="button"
        className="showcase-toolbar__filter-remove"
        title={removeLabel}
        aria-label={removeLabel}
        onClick={onRemove}
      >
        <XIcon size={12} />
      </button>
    </span>
  );
}
