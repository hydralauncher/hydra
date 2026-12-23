import { useContext, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  GraphIcon,
  KebabHorizontalIcon,
  PeopleIcon,
  PersonAddIcon,
  TrophyIcon,
} from "@primer/octicons-react";
import { Button } from "@renderer/components";
import {
  DropdownMenu,
  type DropdownMenuItem,
} from "@renderer/components/dropdown-menu/dropdown-menu";
import { userProfileContext } from "@renderer/context";
import { useUserDetails } from "@renderer/hooks";
import { bridge } from "@renderer/platform";
import { AuthPage } from "@shared";
import { AddFriendModal } from "../profile-content/add-friend-modal";
import { AllBadgesModal } from "../profile-content/all-badges-modal";
import { AllFriendsModal } from "../profile-content/all-friends-modal";
import { StatsModal } from "../profile-content/showcase/stats-modal";

type OpenWindow = "friends" | "add-friend" | "badges" | "stats";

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
  const buttonRef = useRef<HTMLButtonElement>(null);

  if (!userProfile) return null;

  const closeWindow = () => {
    setOpenWindow(null);
    buttonRef.current?.focus({ preventScroll: true });
  };

  const openFriends = () => {
    if (!userDetails) {
      void bridge.openAuthWindow(AuthPage.SignIn);
      return;
    }
    setOpenWindow("friends");
  };

  return (
    <>
      <DropdownMenu
        align="end"
        title={t("profile_more_actions")}
        focusOnClose={buttonRef}
        items={[
          ...leadingItems,
          {
            label: t("friends"),
            icon: <PeopleIcon />,
            show: !isLocked,
            track: "profile_friends",
            onClick: openFriends,
          },
          {
            label: t("add_friends"),
            icon: <PersonAddIcon />,
            show: isMe,
            track: "friend_add",
            onClick: () => setOpenWindow("add-friend"),
          },
          {
            label: t("badges"),
            icon: <TrophyIcon />,
            show: !isLocked && userProfile.badges.length > 0,
            track: "profile_badges",
            onClick: () => setOpenWindow("badges"),
          },
          {
            label: t("stats_and_activity"),
            icon: <GraphIcon />,
            show: !isLocked,
            track: "profile_stats",
            onClick: () => setOpenWindow("stats"),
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

      <AllFriendsModal
        visible={openWindow === "friends"}
        onClose={closeWindow}
        userId={userProfile.id}
        isMe={isMe}
      />
      <AddFriendModal
        visible={openWindow === "add-friend"}
        onClose={closeWindow}
      />
      <AllBadgesModal visible={openWindow === "badges"} onClose={closeWindow} />
      <StatsModal visible={openWindow === "stats"} onClose={closeWindow} />
    </>
  );
}
