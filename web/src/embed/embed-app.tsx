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

import { postToHost } from "./host";

interface GameEventDetail {
  shop?: string;
  objectId?: string;
  favorite?: boolean;
  pinned?: boolean;
}
import "../app.scss";
import "./embed.scss";

export function EmbedApp() {
  const dispatch = useAppDispatch();
  const { updateLibrary } = useLibrary();
  const { fetchUserDetails, updateUserDetails } = useUserDetails();
  const { hideHydraCloudModal, isHydraCloudModalVisible, hydraCloudFeature } =
    useSubscription();
  const toast = useAppSelector((state) => state.toast);

  useEffect(() => {
    if (!isHydraCloudModalVisible) return;
    postToHost({ type: "hydra-cloud", feature: hydraCloudFeature ?? "" });
    hideHydraCloudModal();
  }, [isHydraCloudModalVisible, hydraCloudFeature, hideHydraCloudModal]);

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
      postToHost({
        type: "navigate",
        path: `${url.pathname}${url.search}`,
        title: anchor.getAttribute("aria-label") ?? undefined,
      });
    };
    document.addEventListener("click", onClick, true);
    return () => document.removeEventListener("click", onClick, true);
  }, []);

  useEffect(() => {
    const changes: Record<string, (detail: GameEventDetail) => object> = {
      "hydra:game-favorite-toggled": ({ favorite }) => ({ favorite }),
      "hydra:game-pin-toggled": ({ pinned }) => ({ pinned }),
      "hydra:game-removed-from-library": () => ({ removed: true }),
    };
    const listeners = Object.entries(changes).map(([name, change]) => {
      const listener = (event: Event) => {
        const detail = (event as CustomEvent<GameEventDetail>).detail;
        if (!detail?.shop || !detail.objectId) return;
        postToHost({
          type: "library-changed",
          shop: detail.shop,
          objectId: detail.objectId,
          ...change(detail),
        });
      };
      window.addEventListener(name, listener);
      return [name, listener] as const;
    });
    return () => {
      for (const [name, listener] of listeners) {
        window.removeEventListener(name, listener);
      }
    };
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
  const { pathname, search, state } = useLocation();
  const navigate = useNavigate();

  useEffect(() => {
    const flags = (state ?? {}) as {
      openGameOptions?: boolean;
      openRepacks?: boolean;
    };
    let modal: "options" | "repacks" | undefined;
    if (flags.openGameOptions) modal = "options";
    else if (flags.openRepacks) modal = "repacks";
    postToHost({ type: "navigate", path: `${pathname}${search}`, modal });
    const index = (window.history.state as { idx?: number } | null)?.idx ?? 0;
    if (index > 0) navigate(-1);
  }, [pathname, search, state, navigate]);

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
