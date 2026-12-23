import { memo } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import {
  FlameIcon,
  STREAK_STAGES,
  getStreakStageIndex,
  rampColor,
} from "@renderer/components/gamification";
import { useAppSelector } from "@renderer/hooks";
import type { LoginStreak, PassiveProgress, PassiveType } from "@types";
import { useProfileAccent } from "../../profile-showcase/use-profile-accent";
import {
  PASSIVES_PENDING_TOOLTIP_ID,
  PendingModerationBadge,
} from "../pending-moderation-badge";
import { STREAK_DAYS_SHOWN, buildStreakDays } from "../streak-days";

const PASSIVE_RULE_KEYS: Partial<Record<PassiveType, string>> = {
  session: "passive_session_rule",
  review: "passive_review_rule",
  friend: "passive_friend_rule",
};

const getDayBackground = (index: number) =>
  `linear-gradient(90deg, ${rampColor(index / STREAK_DAYS_SHOWN)}, ${rampColor((index + 1) / STREAK_DAYS_SHOWN)})`;

export const StreakCard = memo(function StreakCard({
  streak,
}: Readonly<{ streak: LoginStreak }>) {
  const { t, i18n } = useTranslation("user_profile");
  const userId = useAppSelector((state) => state.userDetails.userDetails?.id);
  const [accent] = useProfileAccent(userId);
  const weekdayFormatter = new Intl.DateTimeFormat(i18n.language, {
    weekday: "narrow",
    timeZone: "UTC",
  });

  const getStageLabel = () => {
    const index = getStreakStageIndex(streak.current);
    if (index === 0) {
      return t("streak_stage_start", { stage: t("streak_stage_spark") });
    }
    const stage = t(`streak_stage_${STREAK_STAGES[index].key}`);
    const next = STREAK_STAGES[index + 1];
    if (!next) return t("streak_stage_top", { stage });
    return t("streak_stage_next", {
      stage,
      next: t(`streak_stage_${next.key}`),
      days: next.minDays,
    });
  };

  return (
    <section className="missions-card">
      <h2>{t("streak_title")}</h2>
      <div className="missions-card__streak">
        <FlameIcon size={48} days={streak.current} tint={accent ?? undefined} />
        <div>
          <strong>{t("streak_in_a_row", { count: streak.current })}</strong>
          <span>{getStageLabel()}</span>
        </div>
      </div>
      <div
        className="missions-card__week"
        role="group"
        aria-label={t("streak_days")}
      >
        {buildStreakDays(streak).map((day, index) => (
          <span
            key={day.date.getTime()}
            className={cn({ "missions-card__today": day.isToday })}
          >
            <i
              style={
                day.isLit ? { background: getDayBackground(index) } : undefined
              }
            />
            {weekdayFormatter.format(day.date)}
          </span>
        ))}
      </div>
      <p>{t("streak_record_hint", { count: streak.record })}</p>
    </section>
  );
});

export function CoinsCard({
  cloudBoostPercent,
}: Readonly<{ cloudBoostPercent: number | null }>) {
  const { t } = useTranslation("user_profile");

  return (
    <section className="missions-card">
      <h2>{t("how_to_earn_coins")}</h2>
      <p>{t("how_to_earn_coins_text")}</p>
      {cloudBoostPercent !== null && (
        <p>{t("cloud_boost_chip", { percent: cloudBoostPercent })}</p>
      )}
    </section>
  );
}

export const XpCard = memo(function XpCard({
  passives,
}: Readonly<{ passives: PassiveProgress[] }>) {
  const { t } = useTranslation("user_profile");

  return (
    <section className="missions-card">
      <h2>{t("how_to_earn_xp")}</h2>
      <ul>
        {passives.map((passive) => {
          const ruleKey = PASSIVE_RULE_KEYS[passive.type];
          const today = t("passive_today", {
            today: passive.today,
            limit: passive.dailyLimit,
          });

          return (
            <li key={passive.type}>
              <div>
                <strong>{t(`passive_${passive.type}`)}</strong>
                <span>
                  {ruleKey ? `${t(ruleKey)} · ${today}` : today}
                  <PendingModerationBadge
                    count={passive.pending}
                    tooltipId={PASSIVES_PENDING_TOOLTIP_ID}
                  />
                </span>
              </div>
              <span className="missions-card__xp">+{passive.xp} XP</span>
            </li>
          );
        })}
      </ul>
      <p>{t("xp_only_level")}</p>
    </section>
  );
});
