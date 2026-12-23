import { useContext, type ComponentType, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import { Link, useParams, type To } from "react-router";
import cn from "classnames";
import {
  CoinIcon,
  FlameIcon,
  STREAK_EMBERS_DAYS,
  STREAK_FIRE_DAYS,
  STREAK_HOT_DAYS,
  StreakFire,
  XpBar,
  getAccentFirePalette,
  getFirePalette,
  useAnimatedNumber,
  useHoverHalo,
} from "@renderer/components/gamification";
import { userProfileContext } from "@renderer/context";
import { useAppSelector, useFormat } from "@renderer/hooks";
import { buildProfilePath, KEEP_SCROLL_STATE } from "@shared";
import type { LevelProgress, LoginStreak } from "@types";
import { useProfileGamification } from "../use-profile-gamification";
import { useTip } from "../profile-widgets/tooltip/use-tip";
import "./profile-gamification-pills.scss";

const LEVEL_PILL_HALO_ALPHA = 0.07;

interface ProfileGamificationPillsProps {
  showCoins?: boolean;
  accent?: string | null;
  barHeight?: number;
  fireCornerRadius?: number;
  flameIcon?: ComponentType<{ days: number; tint?: string }>;
  hideEmptyStreak?: boolean;
}

/** The profile hero pills, fed by the viewed profile. */
export function ProfileGamificationPills({
  showCoins = true,
  accent = null,
  barHeight,
  fireCornerRadius,
  flameIcon,
  hideEmptyStreak = false,
}: Readonly<ProfileGamificationPillsProps>) {
  const { level, loginStreak, coins, isMe } = useProfileGamification();
  const { userProfile } = useContext(userProfileContext);
  const { userId: routeUserId } = useParams();
  const isShopEnabled = useAppSelector(
    (state) => state.gamification.isShopEnabled
  );

  if (!level) return null;

  const profileUserId = routeUserId ?? userProfile?.id;

  return (
    <GamificationPills
      level={level}
      loginStreak={
        hideEmptyStreak && loginStreak?.current === 0 ? null : loginStreak
      }
      coins={showCoins ? coins : null}
      levelTo={
        isMe && profileUserId
          ? buildProfilePath(profileUserId, "missions")
          : undefined
      }
      coinsTo={isShopEnabled ? "/shop" : undefined}
      accent={accent}
      barHeight={barHeight}
      fireCornerRadius={fireCornerRadius}
      flameIcon={flameIcon}
    />
  );
}

interface GamificationPillsProps {
  level: LevelProgress;
  loginStreak?: LoginStreak | null;
  coins?: number | null;
  /** The level pill links here (the Missions tab, a tab switch in place). */
  levelTo?: To;
  coinsTo?: To;
  accent?: string | null;
  barHeight?: number;
  fireCornerRadius?: number;
  flameIcon?: ComponentType<{ days: number; tint?: string }>;
}

/** Level, streak and coins pills. Pills without data are left out. */
export function GamificationPills({
  level,
  loginStreak = null,
  coins = null,
  levelTo,
  coinsTo,
  accent = null,
  barHeight,
  fireCornerRadius,
  flameIcon: StreakFlame = FlameIcon,
}: Readonly<GamificationPillsProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const tip = useTip();
  // The host is a link or a plain box depending on levelTo.
  const halo = useHoverHalo<HTMLElement>(LEVEL_PILL_HALO_ALPHA);
  const shownCoins = useAnimatedNumber(coins ?? 0);

  const streakDays = loginStreak?.current ?? 0;
  const coinsContent = (
    <>
      <CoinIcon />
      <span>
        <strong>{formatNumber(shownCoins)}</strong>{" "}
        {t("coins_label", { count: coins ?? 0 })}
      </span>
    </>
  );

  const levelClassName = cn(
    "profile-gamification-pills__pill",
    "profile-gamification-pills__pill--level",
    { "profile-gamification-pills__pill--clickable": levelTo }
  );

  const levelContent = (
    <>
      <strong
        {...tip(
          level.xpToNextLevel === null
            ? null
            : {
                kind: "text",
                text: t("level_xp_remaining", {
                  xp: formatNumber(Math.max(0, level.xpToNextLevel - level.xp)),
                  level: level.level + 1,
                }),
              }
        )}
      >
        {t("level_number", { level: level.level })}
      </strong>
      <XpBar
        xp={level.xp}
        xpToNextLevel={level.xpToNextLevel}
        trail={halo.intensity}
        color={accent}
        height={barHeight}
        className="profile-gamification-pills__bar"
      />
      <span>
        {level.xpToNextLevel === null
          ? t("max_level")
          : t("xp_progress", {
              xp: formatNumber(level.xp),
              total: formatNumber(level.xpToNextLevel),
            })}
      </span>
      <canvas
        ref={halo.canvasRef}
        className="profile-gamification-pills__halo"
        aria-hidden="true"
      />
    </>
  );

  return (
    <div className="profile-gamification-pills">
      {levelTo ? (
        <Link
          ref={halo.hostRef as RefObject<HTMLAnchorElement>}
          to={levelTo}
          replace
          state={KEEP_SCROLL_STATE}
          className={levelClassName}
          {...halo.handlers}
        >
          {levelContent}
        </Link>
      ) : (
        <div
          ref={halo.hostRef as RefObject<HTMLDivElement>}
          className={levelClassName}
          {...halo.handlers}
        >
          {levelContent}
        </div>
      )}

      {loginStreak && (
        <div
          className={cn(
            "profile-gamification-pills__pill",
            "profile-gamification-pills__pill--streak",
            {
              "profile-gamification-pills__pill--lit":
                streakDays >= STREAK_FIRE_DAYS,
              "profile-gamification-pills__pill--hot":
                streakDays >= STREAK_HOT_DAYS,
            }
          )}
          style={
            {
              "--streak-fire-background": (accent
                ? getAccentFirePalette(accent)
                : getFirePalette(streakDays)
              ).background,
            } as React.CSSProperties
          }
          title={t("streak_tooltip", {
            count: streakDays,
            record: loginStreak.record,
          })}
        >
          {streakDays >= STREAK_EMBERS_DAYS && (
            <StreakFire
              days={streakDays}
              accent={accent}
              cornerRadius={fireCornerRadius}
            />
          )}
          <StreakFlame days={streakDays} tint={accent ?? undefined} />
          <strong>{t("streak_days", { count: streakDays })}</strong>
        </div>
      )}

      {coins !== null &&
        (coinsTo ? (
          <Link
            to={coinsTo}
            className={cn(
              "profile-gamification-pills__pill",
              "profile-gamification-pills__pill--clickable"
            )}
            data-gamification-coins
          >
            {coinsContent}
          </Link>
        ) : (
          <div
            className="profile-gamification-pills__pill"
            data-gamification-coins
          >
            {coinsContent}
          </div>
        ))}
    </div>
  );
}
