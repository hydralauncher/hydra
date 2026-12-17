import { useContext } from "react";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { useFormat } from "@renderer/hooks";
import { MortarBoardIcon } from "@primer/octicons-react";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";

export function useLevelHidden() {
  const { userProfile } = useContext(userProfileContext);
  return !userProfile?.progress;
}

export function LevelWidget({ settings, isEditing }: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const { userProfile } = useContext(userProfileContext);
  const progress = userProfile?.progress;
  if (!progress) {
    return (
      <WidgetEmpty
        icon={<MortarBoardIcon size={20} />}
        text={t(isEditing ? "widget_level_empty_owner" : "widget_level_empty")}
      />
    );
  }

  const isMax = progress.xpToNextLevel === null;
  const percent = isMax
    ? 100
    : Math.min(100, (progress.xp / (progress.xpToNextLevel ?? 1)) * 100);
  const style = settings.style === "gradient" ? "gradient" : "plain";

  return (
    <div className={`level-widget level-widget--${style}`}>
      <span className="level-widget__label">{t("widget_level_name")}</span>
      <strong className="level-widget__value">{progress.level}</strong>
      <div className="level-widget__bar">
        <div className="level-widget__fill" style={{ width: `${percent}%` }} />
      </div>
      <span className="level-widget__hint">
        {isMax
          ? t("max_level")
          : t("xp_progress", {
              xp: formatNumber(progress.xp),
              total: formatNumber(progress.xpToNextLevel ?? 0),
            })}
      </span>
    </div>
  );
}
