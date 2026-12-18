import { Sidebar, Toast } from "@renderer/components";
import { AppHeader } from "./components/app-header/app-header";
import { useHeaderCounts } from "./components/app-header/use-header-counts";
import { AppFooter } from "./components/app-footer/app-footer";
import { BottomNav } from "./components/bottom-nav/bottom-nav";
import {
  useAppDispatch,
  useAppSelector,
  useGamificationFeatureSync,
  useGamificationProgressSync,
  useDragTextSelection,
  useLibrary,
  useUserDetails,
  useToast,
  useScrollRestoration,
} from "@renderer/hooks";
import i18n from "i18next";
import { useCallback, useEffect, useRef, useState } from "react";

import {
  closeToast,
  showToast,
  setLibrarySyncingRemote,
  setLibraryAwaitingAccount,
  setProfileBackground,
  setUserDetails,
  setUserPreferences,
  toggleDraggingDisabled,
} from "@renderer/features";
import { useTranslation } from "react-i18next";
import { Outlet, useLocation, useNavigate } from "react-router";
import { useSubscription } from "./hooks/use-subscription";
import { CloudSubscriptionModal } from "./pages/shared-modals/hydra-cloud/cloud-subscription-modal";
import { AddFriendModal } from "./pages/profile/profile-content/add-friend-modal";
import { CloudGiftNotificationModal } from "./pages/shared-modals/cloud-gift-notification-modal";
import { LevelUpModal } from "./components/gamification";
import { LeaderboardNotificationLayer } from "./components/leaderboard-notification/leaderboard-notification-layer";
import { SocialDock } from "./components/social-dock/social-dock";
import { playMessageSound } from "./pages/chat-window/chat-sounds";

import type { UserPreferences } from "@types";
import "./app.scss";
import { injectCustomCss, removeCustomCss } from "./helpers";
import { openHelpArticle } from "./helpers/help-articles";
import { levelDBService } from "./services/leveldb.service";

import { bridge, getCurrentUser } from "@renderer/platform";
import { toAppPath } from "@shared";

export function App() {
  const { updateLibrary } = useLibrary();
  const headerCounts = useHeaderCounts();

  useDragTextSelection();
  useScrollRestoration();

  const { t } = useTranslation("app");

  const {
    hasActiveSubscription,
    fetchUserDetails,
    updateUserDetails,
    clearUserDetails,
  } = useUserDetails();

  useGamificationFeatureSync();
  useGamificationProgressSync();

  const { hideHydraCloudModal, isHydraCloudModalVisible, hydraCloudFeature } =
    useSubscription();

  const dispatch = useAppDispatch();

  const navigate = useNavigate();
  const location = useLocation();

  const draggingDisabled = useAppSelector(
    (state) => state.window.draggingDisabled
  );

  const toast = useAppSelector((state) => state.toast);

  const { showSuccessToast } = useToast();

  const [showAddFriendModal, setShowAddFriendModal] = useState(false);

  // General > Start page: where a fresh visit lands, and whether the friends
  // panel opens with it. Only the first load of the tab counts.
  const appliedStartPreferences = useRef(false);
  useEffect(() => {
    if (appliedStartPreferences.current) return;
    appliedStartPreferences.current = true;

    void levelDBService
      .get("userPreferences", null, "json")
      .then((stored) => {
        const preferences = stored as UserPreferences | null;
        // Read now, not at first render: the person may have moved on
        // while the preferences loaded.
        if (
          preferences?.launchToLibraryPage &&
          window.location.pathname === "/"
        ) {
          navigate("/library", { replace: true });
        }
        if (preferences?.openFriendsWindowOnStartup && getCurrentUser()) {
          bridge.openFriendsWindow();
        }
      })
      .catch(() => {});
  }, [navigate]);

  useEffect(() => {
    Promise.all([
      levelDBService.get("userPreferences", null, "json"),
      updateLibrary(),
    ]).then(([preferences]) => {
      dispatch(setUserPreferences(preferences as UserPreferences | null));
    });
  }, [navigate, location.pathname, dispatch, updateLibrary]);

  useEffect(() => {
    const unsubscribe = bridge.onUserPreferencesUpdated((preferences) => {
      if (!preferences) {
        dispatch(setUserPreferences(null));
        return;
      }

      if (preferences.language && preferences.language !== i18n.language) {
        void i18n.changeLanguage(preferences.language);
      }

      dispatch(setUserPreferences(preferences));
    });

    return () => {
      unsubscribe();
    };
  }, [dispatch]);

  useEffect(() => {
    const refreshLibrary = () => {
      void updateLibrary();
    };

    window.addEventListener("hydra:game-visibility-updated", refreshLibrary);
    return () =>
      window.removeEventListener(
        "hydra:game-visibility-updated",
        refreshLibrary
      );
  }, [updateLibrary]);

  // Guide links open the help center's public article in a new tab.
  useEffect(() => {
    const onClick = async (event: MouseEvent) => {
      const target = (event.target as HTMLElement).closest(
        "[data-open-article]"
      );
      if (!target) return;
      const article = target.getAttribute("data-open-article");
      if (!article) return;
      const userPreferences = await bridge.getUserPreferences();
      openHelpArticle(article, userPreferences?.language ?? i18n.language);
    };

    window.addEventListener("click", onClick);

    return () => {
      window.removeEventListener("click", onClick);
    };
  }, []);

  const loadUserDetails = useCallback(async () => {
    const cachedUserDetails = window.localStorage.getItem("userDetails");

    if (cachedUserDetails) {
      const { profileBackground, ...userDetails } =
        JSON.parse(cachedUserDetails);

      dispatch(setUserDetails(userDetails));
      dispatch(setProfileBackground(profileBackground));
    }

    const userDetails = await fetchUserDetails().catch(() => null);

    if (userDetails) {
      updateUserDetails(userDetails);
    }
  }, [fetchUserDetails, updateUserDetails, dispatch]);

  useEffect(() => {
    loadUserDetails();
  }, [loadUserDetails]);

  const onSignIn = useCallback(() => {
    dispatch(setLibraryAwaitingAccount(true));
    fetchUserDetails().then((response) => {
      if (response) {
        updateUserDetails(response);
        showSuccessToast(t("successfully_signed_in"));
      }
    });
  }, [dispatch, fetchUserDetails, t, showSuccessToast, updateUserDetails]);

  useEffect(() => {
    let hasReceivedSyncState = false;

    void bridge.getRemoteLibrarySyncState().then((syncing) => {
      if (!hasReceivedSyncState) dispatch(setLibrarySyncingRemote(syncing));
    });

    return bridge.onRemoteLibrarySyncStateChange((syncing) => {
      hasReceivedSyncState = true;

      if (syncing) {
        dispatch(setLibrarySyncingRemote(true));
        return;
      }

      void updateLibrary().finally(() => {
        dispatch(setLibrarySyncingRemote(false));
        dispatch(setLibraryAwaitingAccount(false));
      });
    });
  }, [dispatch, updateLibrary]);

  useEffect(() => {
    const listeners = [
      bridge.onSignIn(onSignIn),
      bridge.onLibraryBatchComplete(() => {
        updateLibrary();
      }),
      bridge.onSignOut(() => {
        clearUserDetails();
        void updateLibrary();
      }),
    ];

    return () => {
      listeners.forEach((unsubscribe) => unsubscribe());
    };
  }, [onSignIn, updateLibrary, clearUserDetails]);

  useEffect(() => {
    const observer = new MutationObserver(() => {
      const modal = document.body.querySelector("[data-hydra-dialog]");

      dispatch(toggleDraggingDisabled(Boolean(modal)));
    });
    observer.observe(document.body, {
      attributes: false,
      childList: true,
    });
    return () => observer.disconnect();
  }, [dispatch, draggingDisabled]);

  const loadAndApplyTheme = useCallback(async () => {
    const allThemes = (await levelDBService.values("themes")) as {
      isActive?: boolean;
      code?: string;
    }[];
    const activeTheme = allThemes.find((theme) => theme.isActive);
    if (activeTheme?.code) {
      injectCustomCss(activeTheme.code);
    } else {
      removeCustomCss();
    }
  }, []);

  useEffect(() => {
    loadAndApplyTheme();
  }, [loadAndApplyTheme]);

  useEffect(() => {
    const unsubscribe = bridge.onCustomThemeUpdated(() => {
      loadAndApplyTheme();
    });

    return () => unsubscribe();
  }, [loadAndApplyTheme]);

  useEffect(() => {
    const unsubscribe = bridge.onNavigate((path) => {
      navigate(toAppPath(path));
    });

    return () => unsubscribe();
  }, [navigate]);

  useEffect(() => {
    const unsubscribe = bridge.onOpenAddFriendModal(() => {
      setShowAddFriendModal(true);
    });

    return () => unsubscribe();
  }, []);

  useEffect(() => {
    const unsubscribe = bridge.onShowToast((toast) => {
      dispatch(showToast(toast));
    });

    return () => unsubscribe();
  }, [dispatch]);

  // Sent while the chat panel is closed.
  useEffect(() => {
    return bridge.onChatMessageSound(() => {
      void playMessageSound();
    });
  }, []);

  const handleToastClose = useCallback(() => {
    dispatch(closeToast());
  }, [dispatch]);

  const handleToastAction = useCallback(() => {
    if (toast.action?.kind === "reload") window.location.reload();
  }, [toast.action]);

  return (
    <>
      <AppHeader
        hasActiveSubscription={hasActiveSubscription}
        counts={headerCounts}
      />

      <Toast
        visible={toast.visible}
        title={toast.title}
        message={toast.message}
        type={toast.type}
        action={toast.action}
        onAction={handleToastAction}
        onClose={handleToastClose}
        duration={toast.duration}
      />

      <LevelUpModal />

      <CloudSubscriptionModal
        visible={isHydraCloudModalVisible}
        onClose={hideHydraCloudModal}
        feature={hydraCloudFeature || undefined}
      />

      <CloudGiftNotificationModal />

      <LeaderboardNotificationLayer />

      <AddFriendModal
        visible={showAddFriendModal}
        onClose={() => setShowAddFriendModal(false)}
      />

      <main className="app-shell">
        <Sidebar />

        <article className="container">
          <section className="container__content">
            <Outlet />
          </section>

          <AppFooter />
        </article>

        <SocialDock />
      </main>

      <BottomNav counts={headerCounts} />
    </>
  );
}
