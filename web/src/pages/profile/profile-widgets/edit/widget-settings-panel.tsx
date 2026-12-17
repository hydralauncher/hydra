import { useTranslation } from "react-i18next";
import { ArrowLeftIcon, TrashIcon } from "@primer/octicons-react";
import type { LayoutWidget, WidgetSettings } from "../layout/layout-document";
import { widgetSpec } from "../registry/widget-registry";
import { FloatingPanel } from "./floating-panel";

const SETTINGS_WIDTH = 390;

interface WidgetSettingsPanelProps {
  widget: LayoutWidget;
  onBack: () => void;
  onChange: (patch: WidgetSettings) => void;
  onRemove: () => void;
  onDone: () => void;
}

export function WidgetSettingsPanel({
  widget,
  onBack,
  onChange,
  onRemove,
  onDone,
}: Readonly<WidgetSettingsPanelProps>) {
  const { t } = useTranslation("user_profile");
  const spec = widgetSpec(widget.type);
  const Settings = spec.Settings;

  return (
    <FloatingPanel
      label={t(`widget_${widget.type}_name`)}
      className="floating-panel--settings"
      width={SETTINGS_WIDTH}
      anchorWidgetId={widget.id}
      onClose={onDone}
      leading={
        <button
          type="button"
          className="floating-panel__icon"
          onClick={onBack}
          aria-label={t("widgets_back")}
        >
          <ArrowLeftIcon size={16} />
        </button>
      }
      titles={
        <>
          <h2 className="floating-panel__title">
            {t(`widget_${widget.type}_name`)}
          </h2>
          <p className="floating-panel__subtitle">
            {t(`widget_${widget.type}_desc`)}
          </p>
        </>
      }
      footer={
        <>
          <button
            type="button"
            className="floating-panel__danger"
            onClick={onRemove}
          >
            <TrashIcon size={14} />
            {t("widget_remove")}
          </button>
          <button
            type="button"
            className="floating-panel__primary"
            onClick={onDone}
          >
            {t("widgets_done")}
          </button>
        </>
      }
    >
      {Settings ? (
        <Settings
          settings={widget.settings}
          size={widget.size}
          onChange={onChange}
        />
      ) : (
        <p className="floating-panel__note">{t("widget_no_settings")}</p>
      )}
      <p className="floating-panel__note">{t("widget_size_hint")}</p>
    </FloatingPanel>
  );
}
