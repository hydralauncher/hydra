import { useCallback, useContext, useEffect, useMemo, useState } from "react";
import { userProfileContext } from "@renderer/context";
import {
  BlockedIcon,
  CheckCircleFillIcon,
  CopyIcon,
  GiftIcon,
  PencilIcon,
  PersonAddIcon,
  SignOutIcon,
  XCircleFillIcon,
  XCircleIcon,
} from "@primer/octicons-react";
import { buildGameDetailsPath } from "@renderer/helpers";
import { logger } from "@renderer/logger";
import { getAddFriendErrorKey } from "@renderer/pages/friends-window/add-friend-errors";
import {
  Avatar,
  Button,
  ConfirmationModal,
  FullscreenMediaModal,
  Link,
} from "@renderer/components";
import { useTranslation } from "react-i18next";
import {
  useAppSelector,
  useDate,
  useGamificationProgress,
  useToast,
  useUserDetails,
} from "@renderer/hooks";
import { addSeconds } from "date-fns";
import { Link as RouterLink, useNavigate, useParams } from "react-router";
import { motion } from "framer-motion";
import { AuthPage, buildProfilePath } from "@shared";
import { GameVisibilityBadge } from "@renderer/components/game-visibility-badge/game-visibility-badge";

import type { FriendRequestAction } from "@types";
import { EditProfileModal } from "../edit-profile-modal/edit-profile-modal";
import Skeleton from "react-loading-skeleton";
import { UploadBackgroundImageButton } from "../upload-background-image-button/upload-background-image-button";
import { ProfileGamificationPills } from "./profile-gamification-pills";
import { CoinIcon } from "@renderer/components/gamification";
import "./profile-hero.scss";

import { bridge } from "@renderer/platform";
type FriendAction =
  FriendRequestAction | ("BLOCK" | "UNDO_FRIENDSHIP" | "SEND");

export function ProfileHero() {
  const [showEditProfileModal, setShowEditProfileModal] = useState(false);
  const [showFullscreenAvatar, setShowFullscreenAvatar] = useState(false);
  const [isPerformingAction, setIsPerformingAction] = useState(false);
  const [showSignOutModal, setShowSignOutModal] = useState(false);
  const [isCopyButtonHovered, setIsCopyButtonHovered] = useState(false);
  const [isCopied, setIsCopied] = useState(false);

  const { isMe, getUserProfile, userProfile, heroBackground, backgroundImage } =
    useContext(userProfileContext);
  const {
    signOut,
    updateFriendRequestState,
    sendFriendRequest,
    undoFriendship,
    blockUser,
    userDetails,
  } = useUserDetails();

  const navigate = useNavigate();

  // `/profile/:userId/edit` opens the edit modal on the viewer's own profile.
  const { userId: routeUserId, tab: routeTab } = useParams();
  const editRequested = routeTab === "edit";

  useEffect(() => {
    if (!editRequested || !isMe || !routeUserId) return;
    setShowEditProfileModal(true);
    navigate(buildProfilePath(routeUserId), { replace: true });
  }, [editRequested, isMe, navigate, routeUserId]);

  const { gameRunning } = useAppSelector((state) => state.gameRunning);
  const isShopEnabled = useAppSelector(
    (state) => state.gamification.isEnabled && state.gamification.isShopEnabled
  );
  const { refreshProgress } = useGamificationProgress();

  useEffect(() => {
    if (isMe) void refreshProgress();
  }, [isMe, refreshProgress]);

  const { t } = useTranslation("user_profile");
  const { formatDistance } = useDate();

  const { showSuccessToast, showErrorToast } = useToast();

  const handleSignOut = useCallback(async () => {
    setIsPerformingAction(true);

    try {
      await signOut();

      showSuccessToast(t("successfully_signed_out"));
    } finally {
      setIsPerformingAction(false);
      setShowSignOutModal(false);
    }
    navigate("/");
  }, [navigate, signOut, showSuccessToast, t]);

  const handleFriendAction = useCallback(
    async (userId: string, action: FriendAction) => {
      if (!userProfile) return;

      if (!userDetails) {
        bridge.openAuthWindow(AuthPage.SignIn);
        return;
      }

      setIsPerformingAction(true);

      try {
        if (action === "UNDO_FRIENDSHIP") {
          await undoFriendship(userId).then(getUserProfile);
          return;
        }

        if (action === "BLOCK") {
          await blockUser(userId).then(() => {
            showSuccessToast(t("user_blocked_successfully"));
            navigate(-1);
          });

          return;
        }

        if (action === "SEND") {
          await sendFriendRequest(userProfile.id).then(getUserProfile);
          return;
        }

        await updateFriendRequestState(userId, action).then(getUserProfile);
      } catch (err) {
        // Already friends or a pending request: not failures.
        if (!getAddFriendErrorKey(err)) {
          logger.error("Failed to update friendship", err);
        }
        showErrorToast(t("try_again"));
      } finally {
        setIsPerformingAction(false);
      }
    },
    [
      undoFriendship,
      blockUser,
      sendFriendRequest,
      updateFriendRequestState,
      t,
      showErrorToast,
      getUserProfile,
      navigate,
      showSuccessToast,
      userProfile,
      userDetails,
    ]
  );

  const giftAction = useMemo(() => {
    if (!userProfile || isMe || !userProfile.canReceiveCloudGift) return null;

    return (
      <Button
        data-track="profile_gift"
        theme="cloud"
        onClick={() => {
          if (!userDetails) {
            bridge.openAuthWindow(AuthPage.SignIn);
            return;
          }

          bridge.openCheckout({
            path: "/gift",
            recipientId: userProfile.id,
          });
        }}
        disabled={isPerformingAction}
      >
        <GiftIcon size={16} className="profile-hero__gift-icon" />
        {t("gift_cloud")}
      </Button>
    );
  }, [isMe, isPerformingAction, t, userDetails, userProfile]);

  const profileActions = useMemo(() => {
    if (!userProfile) return null;

    if (isMe) {
      return (
        <>
          {isShopEnabled && (
            <RouterLink
              to="/shop"
              className="button button--outline profile-hero__button--outline profile-hero__link-button"
            >
              <CoinIcon />
              {t("shop")}
            </RouterLink>
          )}

          <Button
            data-track="profile_edit"
            theme="outline"
            onClick={() => setShowEditProfileModal(true)}
            disabled={isPerformingAction}
            className="profile-hero__button--outline"
          >
            <PencilIcon />
            {t("edit_profile")}
          </Button>

          <Button
            data-track="sign_out"
            theme="danger"
            onClick={() => setShowSignOutModal(true)}
            disabled={isPerformingAction}
          >
            <SignOutIcon />
            {t("sign_out")}
          </Button>
        </>
      );
    }

    if (userProfile.relation == null) {
      return (
        <>
          <Button
            data-track="friend_request_send"
            theme="outline"
            onClick={() => handleFriendAction(userProfile.id, "SEND")}
            disabled={isPerformingAction}
            className="profile-hero__button--outline"
          >
            <PersonAddIcon />
            {t("add_friend")}
          </Button>

          <Button
            data-track="friend_block"
            theme="danger"
            onClick={() => handleFriendAction(userProfile.id, "BLOCK")}
            disabled={isPerformingAction}
          >
            <BlockedIcon />
            {t("block_user")}
          </Button>
        </>
      );
    }

    if (userProfile.relation.status === "ACCEPTED") {
      return (
        <>
          <Button
            data-track="friend_remove"
            theme="danger"
            onClick={() =>
              handleFriendAction(userProfile.id, "UNDO_FRIENDSHIP")
            }
            disabled={isPerformingAction}
          >
            <XCircleIcon />
            {t("undo_friendship")}
          </Button>

          <Button
            data-track="friend_block"
            theme="danger"
            onClick={() => handleFriendAction(userProfile.id, "BLOCK")}
            disabled={isPerformingAction}
          >
            <BlockedIcon />
            {t("block_user")}
          </Button>
        </>
      );
    }

    if (userProfile.relation.BId === userProfile.id) {
      return (
        <Button
          data-track="friend_request_cancel"
          theme="outline"
          onClick={() =>
            handleFriendAction(userProfile.relation!.BId, "CANCEL")
          }
          disabled={isPerformingAction}
          className="profile-hero__button--outline"
        >
          <XCircleFillIcon /> {t("cancel_request")}
        </Button>
      );
    }

    return (
      <>
        <Button
          data-track="friend_request_accept"
          theme="outline"
          onClick={() =>
            handleFriendAction(userProfile.relation!.AId, "ACCEPTED")
          }
          disabled={isPerformingAction}
          className="profile-hero__button--outline"
        >
          <CheckCircleFillIcon /> {t("accept_request")}
        </Button>
        <Button
          data-track="friend_request_refuse"
          theme="danger"
          onClick={() =>
            handleFriendAction(userProfile.relation!.AId, "REFUSED")
          }
          disabled={isPerformingAction}
        >
          <XCircleFillIcon /> {t("ignore_request")}
        </Button>
      </>
    );
  }, [
    handleFriendAction,
    isMe,
    t,
    isPerformingAction,
    userProfile,
    isShopEnabled,
  ]);

  const handleAvatarClick = useCallback(() => {
    if (userProfile?.profileImageUrl) {
      setShowFullscreenAvatar(true);
    } else if (isMe) {
      setShowEditProfileModal(true);
    }
  }, [isMe, userProfile?.profileImageUrl]);

  const copyFriendCode = useCallback(() => {
    if (userProfile?.id) {
      bridge.clipboard.writeText(userProfile.id);
      setIsCopied(true);

      const startTime = performance.now();
      const duration = 1200; // 1.2 seconds

      const animate = (currentTime: number) => {
        const elapsed = currentTime - startTime;
        if (elapsed < duration) {
          requestAnimationFrame(animate);
        } else {
          setIsCopied(false);
        }
      };

      requestAnimationFrame(animate);
    }
  }, [userProfile]);

  const currentGame = useMemo(() => {
    if (isMe) {
      if (gameRunning)
        return {
          ...gameRunning,
          objectId: gameRunning.objectId,
          sessionDurationInSeconds: gameRunning.sessionDurationInMillis / 1000,
        };

      return null;
    }
    return userProfile?.currentGame;
  }, [isMe, userProfile, gameRunning]);

  return (
    <>
      <EditProfileModal
        visible={showEditProfileModal}
        onClose={() => setShowEditProfileModal(false)}
      />

      <ConfirmationModal
        visible={showSignOutModal}
        title={t("sign_out_modal_title")}
        descriptionText={t("sign_out_modal_text")}
        confirmButtonLabel={t("sign_out")}
        cancelButtonLabel={t("cancel")}
        confirmButtonTheme="danger"
        buttonsIsDisabled={isPerformingAction}
        onConfirm={() => void handleSignOut()}
        onClose={() => setShowSignOutModal(false)}
      />

      <FullscreenMediaModal
        visible={showFullscreenAvatar}
        onClose={() => setShowFullscreenAvatar(false)}
        src={userProfile?.profileImageUrl}
        alt={userProfile?.displayName}
      />

      <section
        className="profile-hero__content-box"
        style={{ background: !backgroundImage ? heroBackground : undefined }}
      >
        {giftAction && (
          <div className="profile-hero__gift-action">{giftAction}</div>
        )}

        {backgroundImage && (
          <img
            src={backgroundImage}
            alt=""
            className="profile-hero__background-image"
          />
        )}

        <div
          className={`profile-hero__background-overlay ${
            !backgroundImage
              ? "profile-hero__background-overlay--transparent"
              : ""
          }`}
        >
          <div className="profile-hero__user-information">
            <button
              type="button"
              className="profile-hero__avatar-button"
              onClick={handleAvatarClick}
            >
              <Avatar
                size={96}
                alt={userProfile?.displayName}
                src={userProfile?.profileImageUrl}
              />
            </button>

            <div className="profile-hero__information">
              {userProfile ? (
                <div className="profile-hero__display-name-container">
                  <h1 className="profile-hero__display-name">
                    {userProfile?.displayName}
                  </h1>

                  <motion.button
                    data-track="profile_copy_code"
                    type="button"
                    className="profile-hero__copy-button"
                    onClick={copyFriendCode}
                    title={t("copy_friend_code")}
                    onMouseEnter={() => setIsCopyButtonHovered(true)}
                    onMouseLeave={() => setIsCopyButtonHovered(false)}
                    initial={{ width: 28 }}
                    animate={{
                      width: isCopyButtonHovered || isCopied ? 105 : 28,
                    }}
                    transition={{ duration: 0.2, ease: "easeInOut" }}
                  >
                    <motion.span
                      className="profile-hero__friend-code"
                      initial={{ opacity: 0, marginRight: 0 }}
                      animate={{
                        opacity: isCopyButtonHovered || isCopied ? 1 : 0,
                        marginRight: isCopyButtonHovered || isCopied ? 8 : 0,
                      }}
                      transition={{ duration: 0.2, ease: "easeInOut" }}
                    >
                      {isCopied ? t("copied") : userProfile?.id}
                    </motion.span>
                    <CopyIcon size={16} />
                  </motion.button>
                </div>
              ) : (
                <Skeleton width={150} height={28} />
              )}

              <ProfileGamificationPills />

              {currentGame && (
                <div className="profile-hero__current-game-wrapper">
                  <div className="profile-hero__current-game-details">
                    <Link
                      to={buildGameDetailsPath({
                        ...currentGame,
                        objectId: currentGame.objectId,
                      })}
                    >
                      {currentGame.title}
                    </Link>
                    <GameVisibilityBadge
                      isHiddenFromOthers={
                        "isHiddenFromOthers" in currentGame &&
                        currentGame.isHiddenFromOthers === true
                      }
                    />
                  </div>

                  <small>
                    {t("playing_for", {
                      amount: formatDistance(
                        addSeconds(
                          new Date(),
                          -currentGame.sessionDurationInSeconds
                        ),
                        new Date()
                      ),
                    })}
                  </small>
                </div>
              )}
            </div>

            <UploadBackgroundImageButton />
          </div>
        </div>

        <div
          className={`profile-hero__hero-panel ${
            !backgroundImage ? "profile-hero__hero-panel--transparent" : ""
          }`}
          style={{
            background: !backgroundImage ? heroBackground : undefined,
          }}
        >
          <div className="profile-hero__actions">{profileActions}</div>
        </div>
      </section>
    </>
  );
}
