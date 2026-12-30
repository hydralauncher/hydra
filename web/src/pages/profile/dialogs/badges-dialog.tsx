import { useContext } from "react";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { useFormat } from "@renderer/hooks";
import { formatMonthYear } from "../profile-widgets/tooltip/use-completion";
import { ProfileDialog } from "./profile-dialog";
import "./badges-dialog.scss";

export function BadgesDialog({ onClose }: Readonly<{ onClose: () => void }>) {
  const { t, i18n } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const { userProfile, badges } = useContext(userProfileContext);

  const earnedAt = new Map(
    userProfile?.badgesDetails?.map(({ badge, unlockedAt }) => [
      badge,
      unlockedAt,
    ])
  );
  const earned = (userProfile?.badges ?? [])
    .map((name) => badges.find((badge) => badge.name === name))
    .filter((badge) => badge !== undefined);

  return (
    <ProfileDialog
      className="badges-dialog"
      title={t("badges")}
      detail={formatNumber(earned.length)}
      onClose={onClose}
    >
      <ul className="badges-dialog__grid profile-dialog__scroll">
        {earned.map((badge) => {
          const date = earnedAt.get(badge.name);
          return (
            <li key={badge.name} className="badges-dialog__badge">
              <img src={badge.badge.url} alt="" loading="lazy" />
              <b>{badge.title}</b>
              <p>{badge.description}</p>
              {date && (
                <time dateTime={date}>
                  {t("widget_tip_earned", {
                    date: formatMonthYear(new Date(date), i18n.language),
                  })}
                </time>
              )}
            </li>
          );
        })}
      </ul>
    </ProfileDialog>
  );
}
