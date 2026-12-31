import { useCallback, useContext, useEffect, useRef, useState } from "react";
import type { CSSProperties, ReactNode } from "react";
import { createPortal, flushSync } from "react-dom";
import { useTranslation } from "react-i18next";
import { ChevronLeftIcon, ChevronRightIcon } from "@primer/octicons-react";
import cn from "classnames";

import { ScreenshotComments } from "../screenshots/screenshot-comments";
import { isScreenshotApproved } from "../screenshots/screenshot-labels";
import {
  ScreenshotLightboxModals,
  useLightboxModals,
} from "../screenshots/screenshot-lightbox-modals";
import {
  ScreenshotStateStage,
  type ScreenshotPlaceholderStatus,
} from "../screenshots/screenshot-stage";
import type { ScreenshotCollection } from "../screenshots/use-screenshot-collection";
import { userProfileContext } from "@renderer/context";
import { useFeature, useUserDetails } from "@renderer/hooks";
import type { Capture } from "@renderer/pages/profile/profile-content/showcase/capture-model";
import { SouvenirLightboxModals } from "@renderer/pages/profile/profile-content/souvenir-lightbox";
import { getPrimarySouvenirAchievement } from "@shared";

import { useKeyboardInset } from "./use-keyboard-inset";
import { useLoadMoreAhead } from "./use-load-more-ahead";
import { usePhoneLayout } from "./use-phone-layout";
import { useSwipe } from "./use-swipe";
import { useViewerKeys } from "./use-viewer-keys";
import { ViewerTopBar } from "./viewer-bars";
import {
  toShotCapture,
  toSouvenirCapture,
  type PhoneSouvenirControls,
} from "./viewer-captures";
import { ViewerInfo, type ViewerLike } from "./viewer-info";
import { ShotOptions, SouvenirOptions } from "./viewer-options";
import { ViewerSheet } from "./viewer-sheet";
import {
  DEFAULT_ASPECT,
  getShotAspect,
  ShotMedia,
  SouvenirMedia,
  stageContext,
  ViewerSlide,
} from "./viewer-slide";
import { ViewerStrip } from "./viewer-strip";
import { ViewerZoomPill } from "./viewer-zoom-pill";

import "./phone-viewer.scss";

const LOADED_NEIGHBOURS = 2;
const STATE_KEY = "state";

type Sheet = "options" | "comments";

interface PhoneViewerProps {
  items: Capture[];
  total: number | null;
  shots?: ScreenshotCollection;
  souvenirs?: PhoneSouvenirControls;
  onLoadMore?: () => unknown;
}

const getOpenCapture = ({
  shots,
  souvenirs,
}: Pick<PhoneViewerProps, "shots" | "souvenirs">): Capture | null => {
  if (souvenirs?.souvenir) return toSouvenirCapture(souvenirs.souvenir);
  const screenshot = shots?.lightbox.screenshot;
  return screenshot ? toShotCapture(screenshot) : null;
};

const getPlaceholder = ({
  shots,
  souvenirs,
}: Pick<
  PhoneViewerProps,
  "shots" | "souvenirs"
>): ScreenshotPlaceholderStatus | null => {
  if (!shots || souvenirs?.souvenir) return null;
  const { status, screenshot } = shots.lightbox;
  if (status === "closed") return null;
  if (status === "ready") return screenshot ? null : "loading";
  return status;
};

const useViewerLike = (
  capture: Capture | null,
  shots?: ScreenshotCollection,
  souvenirs?: PhoneSouvenirControls
): ViewerLike | null => {
  const { t } = useTranslation(["screenshots", "user_profile"]);
  const { userDetails } = useUserDetails();
  if (!capture) return null;

  const { likeCount: count, likedByMe: isLiked } = capture.item;
  const label = t(isLiked ? "unlike" : "like");
  if (capture.source === "shots") {
    return {
      count,
      isLiked,
      isDisabled:
        !isScreenshotApproved(capture.item) ||
        Boolean(shots?.actions.likingIds.has(capture.item.id)),
      label: userDetails ? label : t("sign_in_to_like"),
      track: "screenshot_like",
      onLike: () => void shots?.actions.toggleLike(capture.item),
    };
  }
  return {
    count,
    isLiked,
    isDisabled: Boolean(souvenirs?.isLiking),
    label: souvenirs?.canLike
      ? label
      : t("sign_in_to_like_souvenir", { ns: "user_profile" }),
    track: "souvenir_like",
    onLike: () => souvenirs?.onLike(capture.item),
  };
};

interface OpenPhoneViewerProps extends PhoneViewerProps {
  layout: "upright" | "rotated";
}

function OpenPhoneViewer({
  layout,
  items,
  total,
  shots,
  souvenirs,
  onLoadMore,
}: Readonly<OpenPhoneViewerProps>) {
  const { t } = useTranslation(["screenshots", "game_details"]);
  const { userProfile } = useContext(userProfileContext);
  const { isFeatureEnabled, Feature } = useFeature();
  const dialogRef = useRef<HTMLDialogElement>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const surfaceRef = useRef<HTMLDivElement>(null);
  const trackRef = useRef<HTMLDivElement>(null);
  const backdropRef = useRef<HTMLDivElement>(null);
  const [isBare, setIsBare] = useState(false);
  const [sheet, setSheet] = useState<Sheet | null>(null);
  const [commentsKey, setCommentsKey] = useState<string | null>(null);
  const [aspect, setAspect] = useState(DEFAULT_ASPECT);
  const [zoom, setZoom] = useState(1);

  const openCapture = getOpenCapture({ shots, souvenirs });
  const placeholder = getPlaceholder({ shots, souvenirs });
  const activeKey = openCapture?.key ?? STATE_KEY;
  const listIndex = items.findIndex(({ key }) => key === activeKey);
  const isListed = listIndex >= 0;
  const list: (Capture | null)[] = isListed ? items : [openCapture];
  const index = Math.max(listIndex, 0);
  const isUpright = layout === "upright";
  const readyCapture = placeholder ? null : openCapture;
  const openShot = readyCapture?.source === "shots" ? readyCapture.item : null;
  const openSouvenir =
    readyCapture?.source === "souvenirs" ? readyCapture.item : null;
  const openSheet = isUpright && readyCapture ? sheet : null;
  const knownTotal = total !== null && total >= items.length ? total : null;
  const like = useViewerLike(readyCapture, shots, souvenirs);

  const closeShot = shots?.lightbox.close;
  const closeSouvenir = souvenirs?.onClose;
  const close = useCallback(() => {
    closeSouvenir?.();
    closeShot?.();
  }, [closeShot, closeSouvenir]);
  const modals = useLightboxModals(close);

  const isShotBehindSouvenir =
    Boolean(souvenirs?.souvenir) &&
    shots !== undefined &&
    shots.lightbox.status !== "closed";
  useEffect(() => {
    if (isShotBehindSouvenir) closeShot?.();
  }, [closeShot, isShotBehindSouvenir]);

  useEffect(() => {
    setSheet(null);
    setCommentsKey(null);
  }, [activeKey]);

  useLoadMoreAhead(isListed ? listIndex : -Infinity, items.length, onLoadMore);

  const goTo = (target: number) => {
    const capture = list[target];
    if (!capture || target === index) return false;
    if (capture.source === "shots") {
      shots?.lightbox.open(capture.item);
      souvenirs?.onLeave();
      return true;
    }
    if (!souvenirs?.onOpen(capture.item)) return false;
    closeShot?.();
    return true;
  };

  const closeTopmost = () => {
    if (openSheet) setSheet(null);
    else modals.handleClose();
  };

  const openComments = () => {
    setCommentsKey(activeKey);
    setSheet("comments");
  };

  useSwipe(surfaceRef, trackRef, backdropRef, {
    keys: list.map((capture) => capture?.key ?? STATE_KEY),
    index,
    aspect,
    isLocked: openSheet !== null,
    onStep: (step) => goTo(index + step),
    onClose: modals.handleClose,
    onTap: () => setIsBare((current) => !current),
    onZoom: (scale) => setZoom(Math.round(scale * 10) / 10),
  });
  useViewerKeys({
    dialogRef,
    rootRef,
    isLocked: openSheet !== null,
    onEscape: closeTopmost,
    onTab: () => flushSync(() => setIsBare(false)),
    onStep: (step) => goTo(index + step),
    onEdge: (edge) => goTo(edge === "first" ? 0 : list.length - 1),
  });
  useKeyboardInset(rootRef);

  const renderMedia = (
    capture: Capture | null,
    isActive: boolean
  ): ReactNode => {
    if (isActive && placeholder) {
      return (
        <ScreenshotStateStage
          status={placeholder}
          context={stageContext}
          onClose={modals.handleClose}
        />
      );
    }
    if (capture?.source === "souvenirs") {
      return (
        <SouvenirMedia
          souvenir={capture.item}
          isHidden={
            !isActive && Boolean(souvenirs?.needsContentWarning(capture.item))
          }
        />
      );
    }
    return (
      capture &&
      shots && (
        <ShotMedia
          screenshot={capture.item}
          onImageError={shots.lightbox.refreshScreenshot}
        />
      )
    );
  };

  const firstShown = Math.max(0, index - LOADED_NEIGHBOURS);

  return createPortal(
    <dialog
      ref={dialogRef}
      className="gallery-lightbox-dialog"
      open
      aria-modal="true"
      aria-label={
        openSouvenir
          ? getPrimarySouvenirAchievement(openSouvenir).displayName
          : t("screenshot")
      }
      data-hydra-dialog
    >
      <div
        ref={rootRef}
        className={cn("gallery-lightbox phone-viewer", {
          "phone-viewer--rotated": !isUpright,
          "phone-viewer--bare": isBare,
          "phone-viewer--raised": openSheet === "comments",
        })}
        style={{ "--media-aspect": aspect } as CSSProperties}
        tabIndex={-1}
      >
        <div ref={backdropRef} className="phone-viewer__backdrop" />
        <div ref={surfaceRef} className="phone-viewer__surface">
          <div ref={trackRef} className="phone-viewer__track">
            {list
              .slice(firstShown, index + LOADED_NEIGHBOURS + 1)
              .map((listed, position) => {
                const offset = firstShown + position - index;
                const capture = offset === 0 ? openCapture : listed;
                return (
                  <ViewerSlide
                    key={capture?.key ?? STATE_KEY}
                    offset={offset}
                    aspect={
                      capture?.source === "shots"
                        ? getShotAspect(capture.item)
                        : null
                    }
                    onAspect={setAspect}
                  >
                    {renderMedia(capture, offset === 0)}
                  </ViewerSlide>
                );
              })}
          </div>
        </div>

        <ViewerTopBar
          position={isListed && knownTotal !== 1 ? index + 1 : null}
          total={knownTotal}
          hasOptions={isUpright && readyCapture !== null}
          isOptionsOpen={openSheet === "options"}
          onClose={closeTopmost}
          onOptions={() =>
            setSheet((current) => (current === "options" ? null : "options"))
          }
        />

        {zoom > 1 && <ViewerZoomPill scale={zoom} />}

        {index > 0 && !openSheet && (
          <button
            type="button"
            className="phone-viewer__step phone-viewer__step--previous"
            aria-label={t("previous_media", { ns: "game_details" })}
            onClick={() => goTo(index - 1)}
          >
            <ChevronLeftIcon size={24} />
          </button>
        )}
        {index < list.length - 1 && !openSheet && (
          <button
            type="button"
            className="phone-viewer__step phone-viewer__step--next"
            aria-label={t("next_media", { ns: "game_details" })}
            onClick={() => goTo(index + 1)}
          >
            <ChevronRightIcon size={24} />
          </button>
        )}

        {isUpright && (
          <div className="phone-viewer__bottom">
            {isListed && items.length > 1 && (
              <ViewerStrip
                items={items}
                index={index}
                total={knownTotal}
                needsContentWarning={souvenirs?.needsContentWarning}
                onSelect={goTo}
                onLoadMore={onLoadMore}
              />
            )}
            {readyCapture && like && (
              <ViewerInfo
                capture={readyCapture}
                showsAuthor={
                  openShot !== null && openShot.owner.id !== userProfile?.id
                }
                like={like}
                commentCount={
                  openShot && isFeatureEnabled(Feature.ScreenshotComments)
                    ? openShot.commentCount
                    : null
                }
                isCommentsOpen={openSheet === "comments"}
                onComments={openComments}
                onNavigateAway={modals.handleClose}
              />
            )}
          </div>
        )}

        {openShot && shots && commentsKey === activeKey && (
          <ViewerSheet
            kind="comments"
            label={t("comments")}
            isOpen={openSheet === "comments"}
            onClose={() => setSheet(null)}
          >
            <ScreenshotComments
              key={openShot.id}
              screenshot={openShot}
              onPatch={shots.onPatch}
              onFailure={shots.lightbox.markFailure}
              onNavigateAway={modals.handleClose}
            />
          </ViewerSheet>
        )}

        {openSheet === "options" && (
          <>
            <button
              type="button"
              className="phone-viewer__veil"
              tabIndex={-1}
              aria-hidden="true"
              onClick={() => setSheet(null)}
            />
            <ViewerSheet
              kind="options"
              label={t("more_actions", { ns: "recompilation" })}
              onClose={() => setSheet(null)}
            >
              {openShot && shots && (
                <ShotOptions
                  screenshot={openShot}
                  actions={shots.actions}
                  modals={modals}
                  onDone={() => setSheet(null)}
                />
              )}
              {openSouvenir && souvenirs && (
                <SouvenirOptions
                  souvenir={openSouvenir}
                  controls={souvenirs}
                  modals={modals}
                  onDone={() => setSheet(null)}
                />
              )}
            </ViewerSheet>
          </>
        )}
      </div>

      {openShot && shots && (
        <ScreenshotLightboxModals
          screenshot={openShot}
          actions={shots.actions}
          isDeleteConfirmationVisible={modals.isDeleteConfirmationVisible}
          isReportModalVisible={modals.isReportModalVisible}
          isManageModalVisible={modals.isManageModalVisible}
          onCloseDeleteConfirmation={modals.hideDeleteConfirmation}
          onCloseReportModal={modals.hideReportModal}
          onCloseManageModal={modals.hideManageModal}
          onDeleted={modals.handleClose}
        />
      )}
      {openSouvenir && souvenirs && (
        <SouvenirLightboxModals
          souvenir={openSouvenir}
          isDeleteConfirmationVisible={modals.isDeleteConfirmationVisible}
          isReportModalVisible={modals.isReportModalVisible}
          isReporting={souvenirs.isReporting}
          onCloseDeleteConfirmation={modals.hideDeleteConfirmation}
          onCloseReportModal={modals.hideReportModal}
          onDelete={souvenirs.onDelete}
          onDeleted={modals.handleClose}
          onReport={souvenirs.onReport}
        />
      )}
    </dialog>,
    document.body
  );
}

export function PhoneViewer(props: Readonly<PhoneViewerProps>) {
  const layout = usePhoneLayout();
  const isOpen =
    getOpenCapture(props) !== null || getPlaceholder(props) !== null;

  return layout && isOpen ? (
    <OpenPhoneViewer {...props} layout={layout} />
  ) : null;
}
