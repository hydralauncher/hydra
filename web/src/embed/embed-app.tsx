import { useCallback, useEffect, useState } from "react";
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

  const [readyMs, setReadyMs] = useState<number | null>(null);

  useEffect(() => {
    const renderer = new URLSearchParams(location.search).get("renderer");
    postToHost({ type: "ready", renderer: renderer ?? "unknown" });
    setReadyMs(Math.round(performance.now()));
  }, []);

  useEffect(() => {
    const onClick = (event: MouseEvent) => {
      if (event.defaultPrevented || event.button !== 0) return;
      const anchor = (event.target as HTMLElement).closest("a[href]");
      if (!(anchor instanceof HTMLAnchorElement)) return;
      const url = new URL(anchor.href, location.href);
      if (url.origin !== location.origin) return;
      if (url.pathname.startsWith("/profile/")) return;
      event.preventDefault();
      postToHost({ type: "navigate", path: `${url.pathname}${url.search}` });
    };
    document.addEventListener("click", onClick, true);
    return () => document.removeEventListener("click", onClick, true);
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

      <RendererBadge readyMs={readyMs} />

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
    const index = (window.history.state as { idx?: number } | null)?.idx ?? 0;
    if (index > 0) navigate(-1);
  }, [pathname, search, navigate]);

  return null;
}

const RENDERERS: Record<string, { label: string; tone: string }> = {
  webview2: { label: "WebView2", tone: "webview" },
  webkitgtk: { label: "WebKitGTK", tone: "webview" },
  wkwebview: { label: "WKWebView", tone: "webview" },
  cef: { label: "CEF (Chromium)", tone: "cef" },
};

const rendererKey = new URLSearchParams(location.search).get("renderer");

function RendererBadge({ readyMs }: Readonly<{ readyMs: number | null }>) {
  const renderer = RENDERERS[rendererKey ?? ""] ?? {
    label: rendererKey ?? "browser",
    tone: "other",
  };
  return (
    <div className={`embed-badge embed-badge--${renderer.tone}`}>
      <strong>{renderer.label}</strong>
      {readyMs !== null && <span>{(readyMs / 1000).toFixed(1)} s</span>}
    </div>
  );
}
