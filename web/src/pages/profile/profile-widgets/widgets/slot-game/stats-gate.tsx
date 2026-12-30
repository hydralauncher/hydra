import { useContext, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import type { WidgetType } from "../../layout/layout-document";
import { WidgetEmpty } from "../widget-empty";
import type { WidgetProps } from "../widget-props";
import type { SlotSection } from "./slot-section";
import { useStatsSection } from "./stats-section";
import type { ReadSlot } from "./use-slot-section";
import "../widget-text.scss";
import "./stats-widget.scss";

export type StatsData = SlotSection & { data: Record<string, unknown> };

interface StatsGateProps {
  type: WidgetType;
  prefix: string;
  widget: Pick<WidgetProps, "widgetId" | "settings" | "isEditing">;
  readSlot?: ReadSlot;
  children: (section: StatsData) => ReactNode;
}

export function StatsGate({
  type,
  prefix,
  widget: { widgetId, settings, isEditing },
  readSlot,
  children,
}: Readonly<StatsGateProps>) {
  const { isMe } = useContext(userProfileContext);
  const { t } = useTranslation("user_profile");
  const { section, pending, unsaved } = useStatsSection(
    widgetId,
    settings,
    type,
    isEditing,
    readSlot
  );
  const label = t(`widget_${type}_name`);

  if (!section) {
    if (pending) return <div className="stats-fit" />;
    return (
      <WidgetEmpty
        label={label}
        text={t(
          unsaved ? `${prefix}_empty_after_save` : `${prefix}_empty_no_stats`
        )}
      />
    );
  }

  const { data, state } = section;
  if (state !== "ok" || !data) {
    let message = t(`${prefix}_empty_no_stats`);
    if (state === "hidden") message = t(`${prefix}_empty_hidden`);
    else if (isMe) message = t(`${prefix}_empty_no_stats_owner`);
    return <WidgetEmpty label={label} text={message} />;
  }
  return children({ ...section, data });
}
