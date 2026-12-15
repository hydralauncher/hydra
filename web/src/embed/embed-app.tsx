import { useCallback, useEffect } from "react";
import { Outlet, useLocation, useNavigate } from "react-router";

import { Toast } from "@renderer/components";
import { LevelUpModal } from "@renderer/components/gamification";
import {
  closeToast,
  setProfileBackground,
  setUserDetails,
} from "@renderer/features";
import {
  useAppDispatch,
  useAppSelector,
  useGamificationFeatureSync,
  useGamificationProgressSync,
  useLibrary,
  useUserDetails,
} from "@renderer/hooks";
import { useSubscription } from "@renderer/hooks/use-subscription";
import { CloudSubscriptionModal } from "@renderer/pages/shared-modals/hydra-cloud/cloud-subscription-modal";

import { postToHost } from "./host";
import "../app.scss";
import "./embed.scss";

export function EmbedApp() {
  const dispatch = useAppDispatch();
  const { updateLibrary } = useLibrary();
  const { fetchUserDetails, updateUserDetails } = useUserDetails();
  const { hideHydraCloudModal, isHydraCloudModalVisible, hydraCloudFeature } =
    useSubscription();
  const toast = useAppSelector((state) => state.toast);

  useGamificationFeatureSync();
  useGamificationProgressSync();

  useEffect(() => {
    void updateLibrary();
  }, [updateLibrary]);

  useEffect(() => {
    const cached = window.localStorage.getItem("userDetails");
    if (cached) {
      const { profileBackground, ...userDetails } = JSON.parse(cached);
      dispatch(setUserDetails(userDetails));
      dispatch(setProfileBackground(profileBackground));
    }
    void fetchUserDetails()
      .catch(() => null)
      .then((details) => {
        if (details) updateUserDetails(details);
      });
  }, [dispatch, fetchUserDetails, updateUserDetails]);

  useEffect(() => {
    const renderer = new URLSearchParams(location.search).get("renderer");
    postToHost({ type: "ready", renderer: renderer ?? "unknown" });
  }, []);

  const handleToastClose = useCallback(() => {
    dispatch(closeToast());
  }, [dispatch]);

  return (
    <>
      <Toast
        visible={toast.visible}
        title={toast.title}
        message={toast.message}
        type={toast.type}
        onClose={handleToastClose}
        duration={toast.duration}
      />

      <LevelUpModal />

      <CloudSubscriptionModal
        visible={isHydraCloudModalVisible}
        onClose={hideHydraCloudModal}
        feature={hydraCloudFeature || undefined}
      />

      <main className="embed-shell">
        <article className="container">
          <section className="container__content">
            <Outlet />
          </section>
        </article>
      </main>
    </>
  );
}

export function HostNavigation() {
  const { pathname, search } = useLocation();
  const navigate = useNavigate();

  useEffect(() => {
    postToHost({ type: "navigate", path: `${pathname}${search}` });
    if (window.history.length > 1) navigate(-1);
    else navigate("/profile/me", { replace: true });
  }, [pathname, search, navigate]);

  return null;
}
