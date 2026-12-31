import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  AlertIcon,
  EyeClosedIcon,
  ImageIcon,
  LockIcon,
  ShieldIcon,
} from "@primer/octicons-react";
import cn from "classnames";

import { Button } from "../button/button";
import {
  GalleryLightboxImage,
  type GalleryImageRenderContext,
} from "@renderer/pages/game-details/gallery-slider/gallery-lightbox";
import type { GalleryMediaItem } from "@renderer/pages/game-details/gallery-slider/gallery-slider";
import { useScreenshotImageFallback } from "@shared";
import type { ProfileScreenshot } from "@types";

import { ProgressiveScreenshotImage } from "./progressive-screenshot-image";
import type { ScreenshotLightboxStatus } from "./use-screenshot-collection";
import { SensitiveScreenshotModal } from "./sensitive-screenshot-modal";
import { useScreenshotSpoiler } from "./use-screenshot-spoiler";
import { useSensitiveScreenshotConfirmation } from "./use-sensitive-screenshot";

import "./screenshot-lightbox.scss";

export const toScreenshotGalleryItem = (
  screenshot: ProfileScreenshot,
  alt: string
): GalleryMediaItem => ({
  id: screenshot.id,
  type: "image",
  src: screenshot.imageUrl ?? undefined,
  thumbnail: screenshot.thumbnailUrl ?? undefined,
  alt,
});

export type ScreenshotPlaceholderStatus = Exclude<
  ScreenshotLightboxStatus,
  "closed" | "ready"
>;

type ThumbnailFallback = "none" | "active" | "failed";

interface ScreenshotStageProps {
  screenshot: ProfileScreenshot;
  item: GalleryMediaItem;
  context: GalleryImageRenderContext;
  onImageError: (screenshot: ProfileScreenshot) => Promise<void>;
}

export function ScreenshotStage({
  screenshot,
  item,
  context,
  onImageError,
}: Readonly<ScreenshotStageProps>) {
  const { t } = useTranslation("screenshots");
  const { isHidden: isSpoilerHidden, reveal } =
    useScreenshotSpoiler(screenshot);
  const sensitive = useSensitiveScreenshotConfirmation(screenshot);
  const { hasImage, isRefreshing, handleImageError } =
    useScreenshotImageFallback(screenshot.imageUrl, () =>
      onImageError(screenshot)
    );
  const [thumbnailFallback, setThumbnailFallback] =
    useState<ThumbnailFallback>("none");
  const isShowingThumbnail =
    !hasImage &&
    thumbnailFallback === "active" &&
    Boolean(screenshot.thumbnailUrl);
  const onReadyRef = useRef(context.onReady);
  onReadyRef.current = context.onReady;

  useEffect(() => {
    if (!hasImage) onReadyRef.current();
  }, [hasImage]);

  if (!hasImage && !isShowingThumbnail) {
    return (
      <div
        className="screenshot-stage__placeholder"
        role="img"
        aria-label={item.alt}
      >
        <ImageIcon size={48} />
        <span>
          {isRefreshing ? t("loading_screenshot") : t("image_unavailable")}
        </span>
      </div>
    );
  }

  return (
    <>
      <GalleryLightboxImage
        item={{ ...item, src: screenshot.imageUrl ?? undefined }}
        onImageError={() => void handleImageError()}
        renderMedia={(handlers) => (
          <ProgressiveScreenshotImage
            className={cn(
              "gallery-lightbox__image",
              "screenshot-stage__image",
              {
                "screenshot-stage__image--spoiler":
                  sensitive.isHidden || isSpoilerHidden,
              }
            )}
            fit="contain"
            thumbHash={screenshot.thumbHash}
            sources={
              isShowingThumbnail
                ? [screenshot.thumbnailUrl]
                : [screenshot.thumbnailUrl, screenshot.imageUrl]
            }
            alt={item.alt}
            onBestLayerLoad={(image) => {
              if (screenshot.width > 0 && screenshot.height > 0) {
                handlers.onAspectRatioReady(
                  screenshot.width / screenshot.height
                );
                return;
              }
              handlers.onImageLoad(image);
            }}
            onError={(hasLoadedLowerSource) => {
              if (isShowingThumbnail) {
                setThumbnailFallback("failed");
                return;
              }
              if (hasLoadedLowerSource && thumbnailFallback !== "failed") {
                setThumbnailFallback("active");
                void handleImageError();
                return;
              }
              handlers.onImageError();
            }}
            onDoubleClick={handlers.onDoubleClick}
          />
        )}
        {...context}
      >
        {sensitive.isHidden ? (
          <button
            type="button"
            className="screenshot-stage__spoiler"
            onClick={() => sensitive.requestReveal()}
          >
            <ShieldIcon size={24} />
            <span>{t("sensitive_content")}</span>
          </button>
        ) : null}
        {!sensitive.isHidden && isSpoilerHidden ? (
          <button
            type="button"
            className="screenshot-stage__spoiler"
            onClick={reveal}
          >
            <EyeClosedIcon size={24} />
            <span>{t("spoiler_reveal")}</span>
          </button>
        ) : null}
      </GalleryLightboxImage>

      <SensitiveScreenshotModal {...sensitive.modalProps} />
    </>
  );
}

interface ScreenshotStateStageProps {
  status: ScreenshotPlaceholderStatus;
  context: GalleryImageRenderContext;
  onClose: () => void;
}

export function ScreenshotStateStage({
  status,
  context,
  onClose,
}: Readonly<ScreenshotStateStageProps>) {
  const { t } = useTranslation("screenshots");
  const onReadyRef = useRef(context.onReady);
  onReadyRef.current = context.onReady;
  const content = {
    loading: { icon: <ImageIcon size={32} />, text: t("loading_screenshot") },
    private: { icon: <LockIcon size={32} />, text: t("screenshot_private") },
    unavailable: {
      icon: <AlertIcon size={32} />,
      text: t("screenshot_unavailable"),
    },
  }[status];

  useEffect(() => {
    onReadyRef.current();
  }, []);

  return (
    <output className="screenshot-lightbox__state">
      <span className="screenshot-lightbox__state-icon">{content.icon}</span>
      <p>{content.text}</p>
      {status === "loading" ? null : (
        <Button theme="outline" onClick={onClose}>
          {t("close")}
        </Button>
      )}
    </output>
  );
}
