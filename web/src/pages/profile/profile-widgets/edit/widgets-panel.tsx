import { useState, type PointerEvent as ReactPointerEvent } from "react";
import { useTranslation } from "react-i18next";
import {
  CheckCircleFillIcon,
  LockIcon,
  SearchIcon,
  XIcon,
} from "@primer/octicons-react";
import cn from "classnames";
import type { WidgetType } from "../layout/layout-document";
import {
  WIDGET_REGISTRY,
  type WidgetCategory,
  type WidgetSpec,
} from "../registry/widget-registry";
import { FloatingPanel } from "./floating-panel";

type Filter = "all" | WidgetCategory;

const FILTERS: readonly Filter[] = ["all", "profile", "stats", "games"];

interface WidgetsPanelProps {
  placedTypes: ReadonlySet<WidgetType>;
  onAdd: (type: WidgetType) => void;
  onDragStart: (event: ReactPointerEvent, type: WidgetType) => void;
  wasDragged: () => boolean;
  onClose: () => void;
}

export function WidgetsPanel({
  placedTypes,
  onAdd,
  onDragStart,
  wasDragged,
  onClose,
}: Readonly<WidgetsPanelProps>) {
  const { t } = useTranslation("user_profile");
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<Filter>("all");

  const needle = query.trim().toLowerCase();
  const items = WIDGET_REGISTRY.filter(
    (spec) =>
      (filter === "all" || spec.category === filter) &&
      (!needle ||
        `${t(`widget_${spec.id}_name`)} ${t(`widget_${spec.id}_desc`)}`
          .toLowerCase()
          .includes(needle))
  );

  const renderCard = (spec: WidgetSpec) => {
    const added = spec.singleton && placedTypes.has(spec.id);
    const locked = spec.cloudOnly;
    const disabled = added || locked;
    const Preview = spec.Preview;
    return (
      <button
        key={spec.id}
        type="button"
        className={cn("widget-card", {
          "widget-card--added": added,
          "widget-card--locked": locked,
        })}
        aria-disabled={disabled}
        onPointerDown={(event) => {
          if (!disabled) onDragStart(event, spec.id);
        }}
        onClick={() => {
          if (disabled || wasDragged()) return;
          onAdd(spec.id);
        }}
      >
        <span className="widget-card__preview">
          <Preview />
        </span>
        <span className="widget-card__text">
          <span className="widget-card__name">
            {t(`widget_${spec.id}_name`)}
            {spec.cloudOnly && (
              <span className="widget-card__cloud">
                {t("widgets_cloud_badge")}
              </span>
            )}
          </span>
          <span className="widget-card__desc">
            {t(`widget_${spec.id}_desc`)}
          </span>
        </span>
        {added && (
          <CheckCircleFillIcon
            size={16}
            className="widget-card__state"
            aria-label={t("widgets_on_profile")}
          />
        )}
        {locked && <LockIcon size={16} className="widget-card__state" />}
      </button>
    );
  };

  return (
    <FloatingPanel
      label={t("widgets_panel_title")}
      className="floating-panel--library"
      header={
        <>
          <div className="floating-panel__titles">
            <h2 className="floating-panel__title">
              {t("widgets_panel_title")}
            </h2>
            <p className="floating-panel__subtitle">
              {t("widgets_panel_subtitle")}
            </p>
          </div>
          <button
            type="button"
            className="floating-panel__icon"
            onClick={onClose}
            aria-label={t("widgets_close_panel")}
          >
            <XIcon size={16} />
          </button>
        </>
      }
    >
      <label className="panel-search">
        <SearchIcon size={14} />
        <input
          type="text"
          value={query}
          placeholder={t("widgets_search")}
          aria-label={t("widgets_search")}
          onChange={(event) => setQuery(event.target.value)}
        />
      </label>
      <div className="segmented" role="tablist">
        {FILTERS.map((value) => (
          <button
            key={value}
            type="button"
            role="tab"
            aria-selected={filter === value}
            className={cn("segmented__option", {
              "segmented__option--active": filter === value,
            })}
            onClick={() => setFilter(value)}
          >
            {t(`widget_category_${value}`)}
          </button>
        ))}
      </div>
      <div className="widget-cards">
        {items.map(renderCard)}
        {items.length === 0 && (
          <p className="widget-cards__empty">
            {filter === "games"
              ? t("widgets_games_empty")
              : t("widgets_no_results")}
          </p>
        )}
      </div>
    </FloatingPanel>
  );
}
