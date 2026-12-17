import { useTranslation } from "react-i18next";
import {
  ChevronDownIcon,
  ChevronLeftIcon,
  ChevronRightIcon,
  ChevronUpIcon,
  TrashIcon,
} from "@primer/octicons-react";
import cn from "classnames";
import { GRID_COLUMNS, sizeLabel, type WidgetSize } from "../layout/grid-model";
import type { LayoutWidget, WidgetSettings } from "../layout/layout-document";
import { widgetSpec } from "../registry/widget-registry";
import { WidgetMini } from "../registry/widget-mini";
import { SidePanel } from "./side-panel";

interface WidgetSettingsPanelProps {
  widget: LayoutWidget;
  overlapsWith: readonly string[];
  onBack: () => void;
  onChange: (patch: WidgetSettings) => void;
  onResize: (size: WidgetSize) => void;
  onNudge: (dx: number, dy: number) => void;
  onMoveToFree: () => void;
  onRemove: () => void;
  onDone: () => void;
}

const ARROWS = [
  { key: "up", dx: 0, dy: -1, Icon: ChevronUpIcon },
  { key: "left", dx: -1, dy: 0, Icon: ChevronLeftIcon },
  { key: "down", dx: 0, dy: 1, Icon: ChevronDownIcon },
  { key: "right", dx: 1, dy: 0, Icon: ChevronRightIcon },
] as const;

export function WidgetSettingsPanel({
  widget,
  overlapsWith,
  onBack,
  onChange,
  onResize,
  onNudge,
  onMoveToFree,
  onRemove,
  onDone,
}: Readonly<WidgetSettingsPanelProps>) {
  const { t } = useTranslation("user_profile");
  const spec = widgetSpec(widget.type);
  const Settings = spec.Settings;
  const info = spec.infoKey;

  return (
    <SidePanel
      label={t("widgets_edit_label")}
      title={t("widgets_edit_title")}
      subtitle={t("widgets_edit_subtitle")}
      onClose={onDone}
      footer={
        <>
          <button
            type="button"
            className="btn btn-sm btn-danger"
            onClick={onRemove}
          >
            <TrashIcon size={16} className="ic" />
            {t("widget_remove")}
          </button>
          <span className="sp" />
          <button type="button" className="btn btn-sm" onClick={onDone}>
            {t("widgets_done")}
          </button>
        </>
      }
    >
      <button type="button" className="back" onClick={onBack}>
        <ChevronLeftIcon size={16} />
        {t("widgets_all")}
      </button>
      <div className="ws">
        <div className="ws__hd">
          <WidgetMini type={widget.type} className="ws__mini" />
          <div className="ws__tx">
            <h3 className="ws__n">{t(`widget_${widget.type}_name`)}</h3>
            <p className="ws__d">{t(`widget_${widget.type}_desc`)}</p>
          </div>
        </div>

        {overlapsWith.length > 0 && (
          <div className="warn" role="alert">
            <span>
              <b>
                {t("widgets_overlaps_with", {
                  names: overlapsWith.join(", "),
                })}
              </b>{" "}
              {t("widgets_overlaps_hint")}
            </span>
            <button type="button" className="btn btn-sm" onClick={onMoveToFree}>
              {t("widgets_move_free")}
            </button>
          </div>
        )}

        {Settings && (
          <Settings
            settings={widget.settings}
            size={widget.size}
            onChange={onChange}
          />
        )}

        {info && (
          <div className="fl">
            <p className="phint">{t(info)}</p>
          </div>
        )}

        <div className="fl">
          <span>{t("widget_size")}</span>
          <div className="szs" role="radiogroup" aria-label={t("widget_size")}>
            {spec.sizes.map(([w, h]) => {
              const on = w === widget.size.w && h === widget.size.h;
              return (
                <button
                  key={sizeLabel(w, h)}
                  type="button"
                  role="radio"
                  aria-checked={on}
                  className={cn("sz", { "sz--on": on })}
                  onClick={() => onResize([w, h])}
                >
                  <i aria-hidden="true">
                    {Array.from({ length: h * GRID_COLUMNS }, (_, index) => (
                      <b
                        key={index}
                        className={index % GRID_COLUMNS < w ? "f" : undefined}
                      />
                    ))}
                  </i>
                  {sizeLabel(w, h)}
                </button>
              );
            })}
          </div>
          {spec.sizes.length < 2 && (
            <span className="phint">{t("widget_one_size")}</span>
          )}
        </div>

        <div className="fl">
          <span>{t("widget_position")}</span>
          <div className="pos">
            <span className="pos__v">
              {t("widget_position_value", {
                col: widget.pos.col,
                row: widget.pos.row,
              })}
            </span>
            <div className="pad" role="group" aria-label={t("widget_move")}>
              {ARROWS.map(({ key, dx, dy, Icon }) => (
                <button
                  key={key}
                  type="button"
                  className={`btn pad__${key}`}
                  aria-label={t(`widget_move_${key}`)}
                  title={t(`widget_move_${key}_title`)}
                  onClick={() => onNudge(dx, dy)}
                >
                  <Icon size={16} />
                </button>
              ))}
            </div>
          </div>
        </div>
      </div>
    </SidePanel>
  );
}
