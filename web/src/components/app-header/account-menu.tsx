import { useState } from "react";
import { Link, useNavigate } from "react-router";
import { useTranslation } from "react-i18next";
import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import {
  BellIcon,
  ChevronDownIcon,
  DesktopDownloadIcon,
  GearIcon,
  LinkExternalIcon,
  PeopleIcon,
  PersonIcon,
  QuestionIcon,
  SignOutIcon,
} from "@primer/octicons-react";
import cn from "classnames";

import { useToast, useUserDetails } from "@renderer/hooks";
import {
  buildProfilePath,
  HYDRA_DESKTOP_DOWNLOAD_URL,
  HYDRA_HELP_CENTER_URL,
} from "@shared";
import { bridge } from "@renderer/platform";

import { Avatar } from "../avatar/avatar";
import { ConfirmationModal } from "../confirmation-modal/confirmation-modal";
import type { HeaderCounts } from "./use-header-counts";
import "./account-menu.scss";

interface AccountMenuProps {
  counts: HeaderCounts;
  /** "header": avatar, name and chevron. "tab": the phone tab bar's "You". */
  variant?: "header" | "tab";
}

const formatCount = (count: number) => (count > 99 ? "99+" : String(count));

/**
 * The signed-in account menu: profile, notifications, friends, settings and
 * sign out. Links are real links, so they open in a new tab on Ctrl-click.
 */
export function AccountMenu({
  counts,
  variant = "header",
}: Readonly<AccountMenuProps>) {
  const { t } = useTranslation(["app_shell", "user_profile"]);
  const navigate = useNavigate();
  const { userDetails, signOut } = useUserDetails();
  const { showSuccessToast } = useToast();

  const [showSignOutModal, setShowSignOutModal] = useState(false);
  const [isSigningOut, setIsSigningOut] = useState(false);

  if (!userDetails) return null;

  const handleSignOut = async () => {
    setIsSigningOut(true);
    try {
      await signOut();
      showSuccessToast(t("user_profile:successfully_signed_out"));
    } finally {
      setIsSigningOut(false);
      setShowSignOutModal(false);
    }
    navigate("/");
  };

  return (
    <>
      <DropdownMenu.Root
        modal={false}
        onOpenChange={(open) => {
          // Warm the friends cache so the friends panel opens populated.
          if (open) void bridge.prefetchFriends();
        }}
      >
        <DropdownMenu.Trigger asChild>
          {variant === "header" ? (
            <button
              data-track="account_menu"
              type="button"
              className="account-menu__trigger"
              aria-label={t("account_menu")}
            >
              <span className="account-menu__trigger-avatar">
                <Avatar size={30} src={userDetails.profileImageUrl} alt="" />
                {counts.unreadChat > 0 && (
                  <span className="account-menu__dot" aria-hidden="true" />
                )}
              </span>
              <span className="account-menu__trigger-name">
                {userDetails.displayName}
              </span>
              <ChevronDownIcon size={12} className="account-menu__chevron" />
            </button>
          ) : (
            <button
              data-track="account_menu"
              type="button"
              className="bottom-nav__item"
              aria-label={t("account_menu")}
            >
              <span className="bottom-nav__icon">
                <Avatar size={22} src={userDetails.profileImageUrl} alt="" />
              </span>
              <span>{t("you")}</span>
            </button>
          )}
        </DropdownMenu.Trigger>

        <DropdownMenu.Portal>
          <DropdownMenu.Content
            className="account-menu"
            side={variant === "tab" ? "top" : "bottom"}
            align="end"
            sideOffset={6}
            collisionPadding={10}
          >
            <div className="account-menu__identity">
              <Avatar size={36} src={userDetails.profileImageUrl} alt="" />
              <span className="account-menu__identity-name">
                {userDetails.displayName}
              </span>
            </div>

            <DropdownMenu.Separator className="account-menu__separator" />

            <DropdownMenu.Item
              data-track="nav_profile"
              asChild
              className="account-menu__item"
            >
              <Link to={buildProfilePath(userDetails.id)}>
                <PersonIcon size={16} />
                <span>{t("your_profile")}</span>
              </Link>
            </DropdownMenu.Item>

            <DropdownMenu.Item
              data-track="nav_notifications"
              asChild
              className="account-menu__item"
            >
              <Link to="/notifications">
                <BellIcon size={16} />
                <span>{t("notifications")}</span>
                {counts.notifications > 0 && (
                  <span className="account-menu__count">
                    {formatCount(counts.notifications)}
                  </span>
                )}
              </Link>
            </DropdownMenu.Item>

            <DropdownMenu.Item
              data-track="friends_toggle"
              className="account-menu__item"
              onSelect={() => bridge.openFriendsWindow()}
            >
              <PeopleIcon size={16} />
              <span>{t("friends_and_chat")}</span>
              {counts.onlineFriends > 0 && (
                <span className="account-menu__count">
                  {t("friends_online", { count: counts.onlineFriends })}
                </span>
              )}
            </DropdownMenu.Item>

            <DropdownMenu.Item
              data-track="nav_leaderboards"
              asChild
              className={cn("account-menu__item", "account-menu__item--phone")}
            >
              <Link to="/leaderboards">
                <span className="account-menu__icon-slot" aria-hidden="true">
                  <svg width="16" height="16" viewBox="0 0 16 16" fill="none">
                    <path
                      d="M5 2.5h6V6a3 3 0 0 1-6 0zM5 4H3v1a2 2 0 0 0 2 2M11 4h2v1a2 2 0 0 1-2 2M8 9v3M5.5 13.5h5"
                      stroke="currentColor"
                      strokeWidth="1.4"
                      strokeLinecap="round"
                      strokeLinejoin="round"
                    />
                  </svg>
                </span>
                <span>{t("leaderboards")}</span>
              </Link>
            </DropdownMenu.Item>

            <DropdownMenu.Item
              data-track="nav_settings"
              asChild
              className="account-menu__item"
            >
              <Link to="/settings">
                <GearIcon size={16} />
                <span>{t("settings")}</span>
              </Link>
            </DropdownMenu.Item>

            <DropdownMenu.Separator className="account-menu__separator" />

            <DropdownMenu.Item
              data-track="get_desktop"
              asChild
              className="account-menu__item"
            >
              <a
                href={HYDRA_DESKTOP_DOWNLOAD_URL}
                target="_blank"
                rel="noopener noreferrer"
              >
                <DesktopDownloadIcon size={16} />
                <span>{t("get_desktop")}</span>
                <LinkExternalIcon
                  size={12}
                  className="account-menu__external"
                />
              </a>
            </DropdownMenu.Item>

            <DropdownMenu.Item
              data-track="help_center"
              asChild
              className="account-menu__item"
            >
              <a
                href={HYDRA_HELP_CENTER_URL}
                target="_blank"
                rel="noopener noreferrer"
              >
                <QuestionIcon size={16} />
                <span>{t("help_center")}</span>
                <LinkExternalIcon
                  size={12}
                  className="account-menu__external"
                />
              </a>
            </DropdownMenu.Item>

            <DropdownMenu.Separator className="account-menu__separator" />

            <DropdownMenu.Item
              data-track="sign_out"
              className="account-menu__item account-menu__item--danger"
              onSelect={() => setShowSignOutModal(true)}
            >
              <SignOutIcon size={16} />
              <span>{t("sign_out")}</span>
            </DropdownMenu.Item>
          </DropdownMenu.Content>
        </DropdownMenu.Portal>
      </DropdownMenu.Root>

      <ConfirmationModal
        visible={showSignOutModal}
        title={t("user_profile:sign_out_modal_title")}
        descriptionText={t("user_profile:sign_out_modal_text")}
        confirmButtonLabel={t("user_profile:sign_out")}
        cancelButtonLabel={t("user_profile:cancel")}
        confirmButtonTheme="danger"
        buttonsIsDisabled={isSigningOut}
        onConfirm={() => void handleSignOut()}
        onClose={() => setShowSignOutModal(false)}
      />
    </>
  );
}
