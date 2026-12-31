import { useContext, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  GraphIcon,
  KebabHorizontalIcon,
  PeopleIcon,
  TrophyIcon,
} from "@primer/octicons-react";
import { Button } from "@renderer/components";
import {
  DropdownMenu,
  type DropdownMenuItem,
} from "@renderer/components/dropdown-menu/dropdown-menu";
import { userProfileContext } from "@renderer/context";
import { useFormat, useUserDetails } from "@renderer/hooks";
import { bridge } from "@renderer/platform";
import { AuthPage } from "@shared";
import { BadgesDialog } from "../dialogs/badges-dialog";
import { StatsDialog } from "../dialogs/stats-dialog";
import { FriendsDialog } from "../profile-widgets/widgets/friends-dialog";
import "./profile-menu.scss";

type OpenWindow = "friends" | "badges" | "stats";

interface ProfileMoreActionsProps {
  isLocked: boolean;
  disabled?: boolean;
  isRewardAnchor?: boolean;
  leadingItems?: DropdownMenuItem[];
  trailingItems?: DropdownMenuItem[];
}

export function ProfileMoreActions({
  isLocked,
  disabled,
  isRewardAnchor = false,
  leadingItems = [],
  trailingItems = [],
}: Readonly<ProfileMoreActionsProps>) {
  const { t } = useTranslation("user_profile");
  const { userProfile, isMe } = useContext(userProfileContext);
  const { userDetails } = useUserDetails();
  const [openWindow, setOpenWindow] = useState<OpenWindow | null>(null);
  const { formatNumber } = useFormat();
  const buttonRef = useRef<HTMLButtonElement>(null);

  if (!userProfile) return null;

  const totalFriends = userProfile.totalFriends ?? null;

  const openAfterMenu = (next: OpenWindow) =>
    window.setTimeout(() => setOpenWindow(next));

  const closeWindow = () => {
    setOpenWindow(null);
    buttonRef.current?.focus({ preventScroll: true });
  };

  const openFriends = () => {
    if (!userDetails) {
      void bridge.openAuthWindow(AuthPage.SignIn);
      return;
    }
    openAfterMenu("friends");
  };

  return (
    <>
      <DropdownMenu
        align="end"
        className="profile-menu"
        title={t("profile_more_actions")}
        focusOnClose={buttonRef}
        items={[
          ...leadingItems,
          {
            label: t("friends"),
            detail:
              totalFriends === null ? undefined : formatNumber(totalFriends),
            icon: <PeopleIcon />,
            show: !isLocked,
            track: "profile_friends",
            onClick: openFriends,
          },
          {
            label: t("badges"),
            detail: formatNumber(userProfile.badges.length),
            icon: <TrophyIcon />,
            show: !isLocked && userProfile.badges.length > 0,
            track: "profile_badges",
            onClick: () => openAfterMenu("badges"),
          },
          {
            label: t("stats_and_activity"),
            icon: <GraphIcon />,
            show: !isLocked,
            track: "profile_stats",
            onClick: () => openAfterMenu("stats"),
          },
          ...trailingItems,
        ]}
      >
        <Button
          ref={buttonRef}
          theme="outline"
          data-track="profile_more"
          data-gamification-coins={isRewardAnchor ? "" : undefined}
          className="profile-showcase-actions__button profile-showcase-actions__more"
          title={t("profile_more_actions")}
          aria-label={t("profile_more_actions")}
          disabled={disabled}
        >
          <KebabHorizontalIcon />
        </Button>
      </DropdownMenu>

      {openWindow === "friends" && (
        <FriendsDialog
          userId={userProfile.id}
          isMe={isMe}
          total={totalFriends}
          online={null}
          onClose={closeWindow}
        />
      )}
      {openWindow === "badges" && <BadgesDialog onClose={closeWindow} />}
      {openWindow === "stats" && <StatsDialog onClose={closeWindow} />}
    </>
  );
}
