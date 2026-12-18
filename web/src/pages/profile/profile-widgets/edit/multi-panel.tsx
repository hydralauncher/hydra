import { useTranslation } from "react-i18next";
import { TrashIcon, XIcon } from "@primer/octicons-react";
import { Button } from "@renderer/components";
import { sizeLabel } from "../layout/grid-model";
import type { LayoutWidget } from "../layout/layout-document";
import { WidgetMini } from "../registry/widget-mini";
import { TrayPanel } from "./tray-panel";

interface MultiPanelProps {
  widgets: readonly LayoutWidget[];
  onDrop: (id: string) => void;
  onRemoveAll: () => void;
  onClear: () => void;
}

export function MultiPanel({
  widgets,
  onDrop,
  onRemoveAll,
  onClear,
}: Readonly<MultiPanelProps>) {
  const { t } = useTranslation("user_profile");

  return (
    <TrayPanel
      title={t("widgets_selected", { count: widgets.length })}
      subtitle={t("widgets_selected_hint")}
      closeLabel={t("widgets_clear_selection")}
      onClose={onClear}
      footer={
        <>
          <Button
            theme="outline"
            size="small"
            className="tray-panel__danger"
            onClick={onRemoveAll}
          >
            <TrashIcon size={14} />
            {t("widgets_remove_count", { count: widgets.length })}
          </Button>
          <span className="tray-panel__spacer" />
          <Button theme="outline" size="small" onClick={onClear}>
            {t("widgets_clear_selection")}
          </Button>
        </>
      }
    >
      <ul className="multi-list">
        {widgets.map((widget) => {
          const name = t(`widget_${widget.type}_name`);
          return (
            <li key={widget.id} className="multi-list__item">
              <WidgetMini type={widget.type} />
              <span className="multi-list__text">
                <b>{name}</b>
                <span>{sizeLabel(widget.size.w, widget.size.h)}</span>
              </span>
              <button
                type="button"
                className="tray-panel__icon"
                onClick={() => onDrop(widget.id)}
                aria-label={t("widgets_unselect_named", { name })}
                title={t("widgets_unselect")}
              >
                <XIcon size={16} />
              </button>
            </li>
          );
        })}
      </ul>
    </TrayPanel>
  );
}
