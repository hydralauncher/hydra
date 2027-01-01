import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { usePhoneLayout } from "../phone-viewer/use-phone-layout";
import { PhoneViewer } from "../phone-viewer/phone-viewer";
import { toShotCapture } from "../phone-viewer/viewer-captures";
import { GalleryLightbox } from "@renderer/pages/game-details/gallery-slider/gallery-lightbox";
import { useDate } from "@renderer/hooks";
import type { ProfileScreenshot } from "@types";

import { ScreenshotLightboxPanel } from "./screenshot-lightbox-panel";
import {
  ScreenshotLightboxModals,
  useLightboxModals,
} from "./screenshot-lightbox-modals";
import {
  ScreenshotStage,
  ScreenshotStateStage,
  toScreenshotGalleryItem,
  type ScreenshotPlaceholderStatus,
} from "./screenshot-stage";
import { getScreenshotGameTitle } from "./screenshot-labels";
import type { ScreenshotCollection } from "./use-screenshot-collection";

function usePageAdvance(
  items: ProfileScreenshot[],
  feed: ScreenshotCollection["feed"],
  openId: string | null,
  open: (screenshot: ProfileScreenshot) => void
) {
  const [pendingFromId, setPendingFromId] = useState<string | null>(null);
  const { loadMore, hasMore, isLoading, hasLoadMoreFailed } = feed;

  useEffect(() => {
    if (!pendingFromId) return;
    if (pendingFromId !== openId) {
      setPendingFromId(null);
      return;
    }

    const fromIndex = items.findIndex((item) => item.id === pendingFromId);
    const nextItem = fromIndex >= 0 ? items[fromIndex + 1] : undefined;
    if (nextItem) {
      setPendingFromId(null);
      open(nextItem);
      return;
    }

    if (fromIndex < 0 || hasLoadMoreFailed || (!hasMore && !isLoading)) {
      setPendingFromId(null);
    }
  }, [
    hasLoadMoreFailed,
    hasMore,
    isLoading,
    items,
    open,
    openId,
    pendingFromId,
  ]);

  return useCallback(
    (fromId: string) => {
      setPendingFromId(fromId);
      void loadMore();
    },
    [loadMore]
  );
}

interface ScreenshotLightboxProps {
  collection: ScreenshotCollection;
  navigationItems?: ProfileScreenshot[];
}

function ScreenshotGallery({
  collection,
  navigationItems,
}: Readonly<ScreenshotLightboxProps>) {
  const { t } = useTranslation("screenshots");
  const { formatDate } = useDate();
  const { feed, actions, onPatch, lightbox } = collection;
  const { status, screenshot, open, close, refreshScreenshot, markFailure } =
    lightbox;
  const modals = useLightboxModals(close);
  const items = navigationItems ?? feed.items;
  const advancePastEnd = usePageAdvance(
    items,
    feed,
    status === "closed" ? null : (screenshot?.id ?? null),
    open
  );
  const readyScreenshot = status === "ready" ? screenshot : null;
  const listIndex = readyScreenshot
    ? items.findIndex((item) => item.id === readyScreenshot.id)
    : -1;
  const isInList = listIndex >= 0;

  const viewerScreenshots = useMemo(() => {
    if (!readyScreenshot) return [];
    if (!isInList) return [readyScreenshot];
    return items.map((item) =>
      item.id === readyScreenshot.id ? readyScreenshot : item
    );
  }, [isInList, items, readyScreenshot]);

  const describe = useCallback(
    (item: ProfileScreenshot) =>
      t("screenshot_alt", {
        game: getScreenshotGameTitle(item, t),
        date: formatDate(item.capturedAt),
      }),
    [formatDate, t]
  );

  const galleryItems = useMemo(
    () =>
      viewerScreenshots.map((item) =>
        toScreenshotGalleryItem(item, describe(item))
      ),
    [describe, viewerScreenshots]
  );

  if (status === "closed") return null;

  if (!readyScreenshot) {
    const placeholderStatus: ScreenshotPlaceholderStatus =
      status === "ready" ? "loading" : status;

    return (
      <GalleryLightbox
        visible
        items={[
          { id: "screenshot-state", type: "image", alt: t("screenshot") },
        ]}
        index={0}
        showFilmstrip={false}
        showCounter={false}
        trapFocus
        getCaption={() => null}
        renderImage={(_item, context) => (
          <ScreenshotStateStage
            status={placeholderStatus}
            context={context}
            onClose={modals.handleClose}
          />
        )}
        onClose={modals.handleClose}
        onNavigate={() => undefined}
      />
    );
  }

  const screenshotsById = new Map(
    viewerScreenshots.map((item) => [item.id, item])
  );

  return (
    <>
      <GalleryLightbox
        visible
        items={galleryItems}
        index={Math.max(listIndex, 0)}
        showFilmstrip={false}
        showCounter={false}
        trapFocus
        hasMoreAfter={
          isInList &&
          listIndex === items.length - 1 &&
          feed.hasMore &&
          !feed.hasLoadMoreFailed
        }
        onNavigatePastEnd={() => advancePastEnd(readyScreenshot.id)}
        renderImage={(item, context) => {
          const itemScreenshot = screenshotsById.get(item.id);
          if (!itemScreenshot) return null;

          return (
            <ScreenshotStage
              key={item.id}
              screenshot={itemScreenshot}
              item={item}
              context={context}
              onImageError={refreshScreenshot}
            />
          );
        }}
        getCaption={(item, { isSidebarOpen }) =>
          isSidebarOpen
            ? null
            : (screenshotsById.get(item.id)?.description ?? null)
        }
        renderSidebar={() => (
          <ScreenshotLightboxPanel
            screenshot={readyScreenshot}
            actions={actions}
            onPatch={onPatch}
            onFailure={markFailure}
            onClose={modals.handleClose}
            onRequestManage={modals.showManageModal}
            onRequestDelete={modals.showDeleteConfirmation}
            onRequestReport={modals.showReportModal}
          />
        )}
        onClose={modals.handleClose}
        onNavigate={(nextIndex) => {
          const nextScreenshot = viewerScreenshots[nextIndex];
          if (nextScreenshot) open(nextScreenshot);
        }}
      />

      <ScreenshotLightboxModals
        screenshot={readyScreenshot}
        actions={actions}
        isDeleteConfirmationVisible={modals.isDeleteConfirmationVisible}
        isReportModalVisible={modals.isReportModalVisible}
        isManageModalVisible={modals.isManageModalVisible}
        onCloseDeleteConfirmation={modals.hideDeleteConfirmation}
        onCloseReportModal={modals.hideReportModal}
        onCloseManageModal={modals.hideManageModal}
        onDeleted={modals.handleClose}
      />
    </>
  );
}

function ScreenshotPhoneViewer({
  collection,
  navigationItems,
}: Readonly<ScreenshotLightboxProps>) {
  const { feed } = collection;
  const items = navigationItems ?? feed.items;
  const captures = useMemo(() => items.map(toShotCapture), [items]);
  const serverTotal = items.length === feed.items.length ? feed.total : null;

  return (
    <PhoneViewer
      items={captures}
      total={feed.hasMore ? serverTotal : items.length}
      shots={collection}
      onLoadMore={
        feed.hasMore && !feed.isLoading && !feed.hasLoadMoreFailed
          ? feed.loadMore
          : undefined
      }
    />
  );
}

export function ScreenshotLightbox(props: Readonly<ScreenshotLightboxProps>) {
  return usePhoneLayout() ? (
    <ScreenshotPhoneViewer {...props} />
  ) : (
    <ScreenshotGallery {...props} />
  );
}
