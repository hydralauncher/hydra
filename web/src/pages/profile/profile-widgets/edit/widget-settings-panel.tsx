import { useTranslation } from "react-i18next";
import { TrashIcon } from "@primer/octicons-react";
import { Button } from "@renderer/components";
import type { WidgetSize } from "../layout/grid-model";
import type { LayoutWidget, WidgetSettings } from "../layout/layout-document";
import { widgetSpec } from "../registry/widget-registry";
import { SizePicker } from "./size-picker";
import { TrayPanel } from "./tray-panel";

interface WidgetSettingsPanelProps {
  widget: LayoutWidget;
  overlapsWith: readonly string[];
  onBack: () => void;
  onClose: () => void;
  onChange: (patch: WidgetSettings) => void;
  onResize: (size: WidgetSize) => void;
  onMoveToFree: () => void;
  onRemove: () => void;
}

export function WidgetSettingsPanel({
  widget,
  overlapsWith,
  onBack,
  onClose,
  onChange,
  onResize,
  onMoveToFree,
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
          <Button theme="outline" size="small" onClick={onBack}>
            {t("widgets_done")}
          </Button>
        </>
      }
    >
      <div className="widget-settings">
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
          <p className="widget-settings__hint">{t(spec.infoKey)}</p>
        )}

        {Settings && (
          <Settings
            settings={widget.settings}
            size={widget.size}
            onChange={onChange}
          />
        )}

        <div className="widget-settings__field">
          <span className="widget-settings__label">{t("widget_size")}</span>
          <SizePicker
            sizes={spec.sizes}
            current={widget.size}
            onPick={onResize}
          />
          {spec.sizes.length < 2 && (
            <span className="widget-settings__hint">
              {t("widget_one_size")}
            </span>
          )}
        </div>
      </div>
    </TrayPanel>
  );
}
