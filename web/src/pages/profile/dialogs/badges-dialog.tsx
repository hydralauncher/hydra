import { useContext, useEffect } from "react";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { useFormat } from "@renderer/hooks";
import { formatMonthYear } from "../profile-widgets/tooltip/use-completion";
import {
  peelPointer,
  warmOnLoad,
} from "../profile-widgets/widgets/sticker-peel/peel-pointer";
import { peelReset } from "../profile-widgets/widgets/sticker-peel/sticker-peel";
import { ProfileDialog } from "./profile-dialog";
import { ProfileDialogScroll } from "./profile-dialog-scroll";
import "./badges-dialog.scss";

const peel = peelPointer(false);

export function BadgesDialog({ onClose }: Readonly<{ onClose: () => void }>) {
  const { t, i18n } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const { userProfile, badges } = useContext(userProfileContext);

  useEffect(() => peelReset, []);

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
      <ProfileDialogScroll className="badges-dialog__content">
        <ul className="badges-dialog__grid">
          {earned.map((badge) => {
            const date = earnedAt.get(badge.name);
            return (
              <li key={badge.name} className="badges-dialog__badge" {...peel}>
                <img
                  src={badge.badge.url}
                  alt=""
                  loading="lazy"
                  onLoad={warmOnLoad}
                />
                <b title={badge.title}>{badge.title}</b>
                <p title={badge.description}>{badge.description}</p>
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
      </ProfileDialogScroll>
    </ProfileDialog>
  );
}
