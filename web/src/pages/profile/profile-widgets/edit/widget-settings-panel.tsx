import { useTranslation } from "react-i18next";
import cn from "classnames";
import { ArrowDownIcon, ArrowUpIcon, TrashIcon } from "@primer/octicons-react";
import { Button } from "@renderer/components";
import type { WidgetSize } from "../layout/grid-model";
import type { LayoutWidget, WidgetSettings } from "../layout/layout-document";
import { widgetSpec } from "../registry/widget-registry";
import { SizePicker } from "./size-picker";
import { TrayPanel } from "./tray-panel";

interface WidgetOrder {
  position: number;
  total: number;
  onMove: (step: number) => void;
}

interface WidgetSettingsPanelProps {
  widget: LayoutWidget;
  overlapsWith: readonly string[];
  onBack: () => void;
  onDone: () => void;
  onClose: () => void;
  onChange: (patch: WidgetSettings) => void;
  onSay: (text: string) => void;
  onResize: (size: WidgetSize) => void;
  onMoveToFree: () => void;
  order: WidgetOrder | null;
  onRemove: () => void;
}

export function WidgetSettingsPanel({
  widget,
  overlapsWith,
  onBack,
  onDone,
  onClose,
  onChange,
  onSay,
  onResize,
  onMoveToFree,
  order,
  onRemove,
}: Readonly<WidgetSettingsPanelProps>) {
  const { t } = useTranslation("user_profile");
  const spec = widgetSpec(widget.type);
  const Settings = spec.Settings;

  return (
    <TrayPanel
      compact
      title={t(`widget_${widget.type}_name`)}
      subtitle={t(`widget_${widget.type}_desc`)}
      onBack={onBack}
      onClose={onClose}
      footer={
        <>
          <Button
            theme="outline"
            size="small"
            className="tray-panel__danger"
            onClick={onRemove}
          >
            <TrashIcon size={14} />
            {t("widget_remove")}
          </Button>
          <span className="tray-panel__spacer" />
          <Button theme="outline" size="small" onClick={onDone}>
            {t("widgets_done")}
          </Button>
        </>
      }
    >
      <div
        className={cn("widget-settings", {
          "widget-settings--inner-scroll": spec.settingsScroll === "inner",
        })}
      >
        {overlapsWith.length > 0 && (
          <div className="widget-settings__warn" role="alert">
            <span>
              <b>
                {t("widgets_overlaps_with", {
                  names: overlapsWith.join(", "),
                })}
              </b>{" "}
              {t("widgets_overlaps_hint")}
            </span>
            <Button theme="outline" size="small" onClick={onMoveToFree}>
              {t("widgets_move_free")}
            </Button>
          </div>
        )}

        {spec.infoKey && (
          <p className="widget-settings__hint">
            {t(spec.infoKey, {
              context: spec.sizes.length > 1 ? "sizes" : undefined,
            })}
          </p>
        )}

        {Settings && (
          <Settings
            widgetId={widget.id}
            type={widget.type}
            settings={widget.settings}
            size={widget.size}
            onChange={onChange}
            say={onSay}
          />
        )}

        {order && (
          <div className="widget-settings__field">
            <div className="widget-settings__moves">
              <Button
                theme="outline"
                size="small"
                disabled={order.position <= 1}
                onClick={() => order.onMove(-1)}
              >
                <ArrowUpIcon size={14} />
                {t("widget_move_up")}
              </Button>
              <Button
                theme="outline"
                size="small"
                disabled={order.position >= order.total}
                onClick={() => order.onMove(1)}
              >
                <ArrowDownIcon size={14} />
                {t("widget_move_down")}
              </Button>
            </div>
          </div>
        )}

        <div className="widget-settings__field widget-settings__field--size">
          <span className="widget-settings__label">{t("widget_size")}</span>
          <SizePicker
            sizes={spec.sizes}
            current={widget.size}
            onPick={onResize}
          />
          {spec.sizes.length < 2 && (
            <span className="widget-settings__one-size">
              {t("widget_one_size")}
            </span>
          )}
        </div>
      </div>
    </TrayPanel>
  );
}
