import { useTranslation } from "react-i18next";
import { FilterIcon, SearchIcon } from "@primer/octicons-react";
import type { Icon } from "@primer/octicons-react";
import { Button } from "@renderer/components";
import "./list-empty.scss";

interface ListEmptyProps {
  icon: Icon;
  title: string;
  text: string;
  action?: { label: string; onClick: () => void };
}

export function ListEmpty({
  icon: IconComponent,
  title,
  text,
  action,
}: Readonly<ListEmptyProps>) {
  return (
    <div className="list-empty" role="status">
      <span className="list-empty__icon">
        <IconComponent size={16} />
      </span>
      <b className="list-empty__title">{title}</b>
      <p className="list-empty__text">{text}</p>
      {action && (
        <Button theme="outline" size="small" onClick={action.onClick}>
          {action.label}
        </Button>
      )}
    </div>
  );
}

export function SearchEmpty({
  query,
  onClear,
}: Readonly<{ query: string; onClear: () => void }>) {
  const { t } = useTranslation("user_profile");
  return (
    <ListEmpty
      icon={SearchIcon}
      title={t("widget_empty_search_title", { query: query.trim() })}
      text={t("widget_empty_search_text")}
      action={{ label: t("widget_empty_search_clear"), onClick: onClear }}
    />
  );
}

export function FilterEmpty({
  onShowAll,
}: Readonly<{ onShowAll: () => void }>) {
  const { t } = useTranslation("user_profile");
  return (
    <ListEmpty
      icon={FilterIcon}
      title={t("widget_empty_filter_title")}
      text={t("widget_empty_filter_text")}
      action={{ label: t("widget_empty_filter_all"), onClick: onShowAll }}
    />
  );
}
