import { useTranslation } from "react-i18next";
import cn from "classnames";
import { ACH_TIER_KEYS, achTier, formatAchPercent } from "./ach-settings-model";
import { useHighlight } from "./highlight-context";
import { needsInk } from "./level-gradient";
import type { ShowcaseAchievement } from "./use-showcase-achievements";

interface AchItemProps {
  item: ShowcaseAchievement;
}

export function AchItem({ item }: Readonly<AchItemProps>) {
  const { t } = useTranslation("user_profile");
  const highlight = useHighlight();
  const tier = achTier(item.percentage);
  const percent =
    item.percentage === null
      ? null
      : t("widget_ach_percent", { value: formatAchPercent(item.percentage) });

  return (
    <div className="ach__item">
      <span
        className={cn("ach__icon-wrap", {
          "ach__icon-wrap--rays": tier >= 3,
          "ach__icon-wrap--hot": tier === 4,
        })}
      >
        {item.iconUrl ? (
          <img
            className={`ach__icon ach__icon--tier-${tier}`}
            src={item.iconUrl}
            alt=""
            loading="lazy"
          />
        ) : (
          <span className={`ach__icon ach__icon--tier-${tier}`} />
        )}
      </span>
      <div className="ach__text">
        <div className="ach__name">
          <b title={item.displayName}>{item.displayName}</b>
          <i
            className={`ach__tier ach__tier--${tier}`}
            data-tip={percent ?? undefined}
            style={
              tier === 4
                ? { color: needsInk(highlight) ? "#0d0d0d" : "#ffffff" }
                : undefined
            }
            title={item.gameTitle ?? undefined}
          >
            {t(ACH_TIER_KEYS[tier])}
          </i>
        </div>
        {item.description && (
          <span className="ach__description" title={item.description}>
            {item.description}
          </span>
        )}
      </div>
    </div>
  );
}
