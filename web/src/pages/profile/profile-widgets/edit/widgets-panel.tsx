import { useState, type PointerEvent as ReactPointerEvent } from "react";
import { Trans, useTranslation } from "react-i18next";
import { CheckIcon, PlusIcon, SearchIcon } from "@primer/octicons-react";
import cn from "classnames";
import type { WidgetType } from "../layout/layout-document";
import { sizeLabel } from "../layout/grid-model";
import {
  WIDGET_REGISTRY,
  type WidgetCategory,
  type WidgetSpec,
} from "../registry/widget-registry";
import { WidgetMini } from "../registry/widget-mini";
import { SidePanel } from "./side-panel";

type Filter = "all" | WidgetCategory;

const FILTERS: readonly Filter[] = ["all", "profile", "stats", "games"];
const GROUPS: readonly WidgetCategory[] = ["profile", "stats", "games"];

interface WidgetsPanelProps {
  placedTypes: ReadonlySet<WidgetType>;
  target: { col: number; row: number } | null;
  onClearTarget: () => void;
  onAdd: (type: WidgetType) => void;
  onDragStart: (event: ReactPointerEvent, type: WidgetType) => void;
  wasDragged: () => boolean;
  onClose: () => void;
}

export function WidgetsPanel({
  placedTypes,
  target,
  onClearTarget,
  onAdd,
  onDragStart,
  wasDragged,
  onClose,
}: Readonly<WidgetsPanelProps>) {
  const { t } = useTranslation("user_profile");
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<Filter>("all");

  const needle = query.trim().toLowerCase();
  const matches = (spec: WidgetSpec) =>
    !needle ||
    `${t(`widget_${spec.id}_name`)} ${t(`widget_${spec.id}_desc`)}`
      .toLowerCase()
      .includes(needle);

  const groups = GROUPS.filter(
    (group) => filter === "all" || filter === group
  ).map((group) => ({
    group,
    items: WIDGET_REGISTRY.filter(
      (spec) => spec.category === group && matches(spec)
    ),
  }));
  const shown = groups.filter(({ items }) => items.length > 0);

  const renderTile = (spec: WidgetSpec) => {
    const added = spec.singleton && placedTypes.has(spec.id);
    const off = added || spec.cloudOnly;
    const status = added
      ? ""
      : spec.cloudOnly
        ? t("widgets_cloud_badge")
        : spec.sizes.map(([w, h]) => sizeLabel(w, h)).join(" · ");
    return (
      <button
        key={spec.id}
        type="button"
        className={cn("pi", { "pi--off": off, "pi--added": added })}
        aria-disabled={off}
        title={off ? undefined : t("widgets_tile_title")}
        onPointerDown={(event) => {
          if (!off) onDragStart(event, spec.id);
        }}
        onClick={() => {
          if (off || wasDragged()) return;
          onAdd(spec.id);
        }}
      >
        <WidgetMini type={spec.id} />
        <span className="pi__t">
          <b>{t(`widget_${spec.id}_name`)}</b>
          <span>{t(`widget_${spec.id}_desc`)}</span>
        </span>
        <em
          className={cn("tag", { "tag--on tag--ic": added })}
          title={added ? t("widgets_on_profile") : undefined}
        >
          {added && <CheckIcon size={12} className="ic" />}
          {status}
        </em>
      </button>
    );
  };

  return (
    <SidePanel
      label={t("widgets_add_label")}
      title={t("widgets_panel_title")}
      subtitle={t("widgets_panel_subtitle")}
      onClose={onClose}
      after={
        <div className="tip tip--side">
          <Trans
            i18nKey="widgets_tip"
            ns="user_profile"
            components={{ b: <b /> }}
          />
        </div>
      }
    >
      {target && (
        <div className="tgt">
          <PlusIcon size={16} className="ic" />
          {t("widgets_target", target)}
          <button type="button" onClick={onClearTarget}>
            {t("widgets_target_clear")}
          </button>
        </div>
      )}
      <label className="srch">
        <SearchIcon size={16} className="ic" />
        <input
          type="text"
          value={query}
          placeholder={t("widgets_search")}
          aria-label={t("widgets_search")}
          onChange={(event) => setQuery(event.target.value)}
        />
      </label>
      <div className="seg" role="tablist" aria-label={t("widgets_category")}>
        {FILTERS.map((value) => (
          <button
            key={value}
            type="button"
            role="tab"
            aria-selected={filter === value}
            className={filter === value ? "on" : ""}
            onClick={() => setFilter(value)}
          >
            {t(`widget_category_${value}`)}
          </button>
        ))}
      </div>
      {shown.map(({ group, items }) => (
        <div key={group}>
          <div className="grp">
            <h3>{t(`widget_group_${group}`)}</h3>
            <span className="cnt">{items.length}</span>
          </div>
          <div className="tiles">{items.map(renderTile)}</div>
        </div>
      ))}
      {shown.length === 0 && (
        <p className="empty">
          {needle
            ? t("widgets_no_match", { query: query.trim() })
            : t("widgets_games_empty")}
        </p>
      )}
    </SidePanel>
  );
}
