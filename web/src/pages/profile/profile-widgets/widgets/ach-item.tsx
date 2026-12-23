import { useTranslation } from "react-i18next";
import cn from "classnames";
import { ACH_TIER_KEYS, achTier, formatAchPercent } from "./ach-settings-model";
import { useHighlight } from "./highlight-context";
import { needsInk } from "./level-gradient";
import type { ShowcaseAchievement } from "./use-showcase-achievements";
import { peelPointer, warmOnLoad } from "./sticker-peel/peel-pointer";
import { useTip, whenClamped } from "../tooltip/use-tip";
import type { AchTipInfo } from "../tooltip/tip-content";

const ACH_ICON = ".ach__icon";

interface AchItemProps {
  item: ShowcaseAchievement;
  isEditing: boolean;
}

export function AchItem({ item, isEditing }: Readonly<AchItemProps>) {
  const { t } = useTranslation("user_profile");
  const highlight = useHighlight();
  const tier = achTier(item.percentage);
  const percent =
    item.percentage === null
      ? null
      : t("widget_ach_percent", { value: formatAchPercent(item.percentage) });
  const tip = useTip();
  const info: AchTipInfo = {
    game: item.gameTitle,
    gameIcon: item.gameIconUrl,
    tier,
    percent,
    highlight,
  };

  return (
    <div className="ach__item" {...peelPointer(isEditing, ACH_ICON)}>
      <span
        className={cn("ach__icon-wrap", {
          "ach__icon-wrap--rays": tier >= 3,
          "ach__icon-wrap--hot": tier === 4,
        })}
        {...tip(item.gameTitle ? { kind: "game", ...info } : null)}
      >
        <span className={`ach__icon ach__icon--tier-${tier}`}>
          {item.iconUrl && (
            <img src={item.iconUrl} alt="" loading="lazy" onLoad={warmOnLoad} />
          )}
        </span>
      </span>
      <div className="ach__text">
        <div className="ach__name">
          <b {...tip(whenClamped(item.displayName))}>{item.displayName}</b>
          <i
            className={`ach__tier ach__tier--${tier}`}
            data-tip={percent ?? undefined}
            style={
              tier === 4
                ? { color: needsInk(highlight) ? "#0d0d0d" : "#ffffff" }
                : undefined
            }
          >
            {t(ACH_TIER_KEYS[tier])}
          </i>
        </div>
        {item.description && (
          <span
            className="ach__description"
            {...tip(whenClamped(item.description))}
          >
            {item.description}
          </span>
        )}
      </div>
    </div>
  );
}
