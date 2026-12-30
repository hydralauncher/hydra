import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";
import { useTranslation } from "react-i18next";
import { ImageIcon, ShieldIcon } from "@primer/octicons-react";
import cn from "classnames";

import {
  ScreenshotStage,
  toScreenshotGalleryItem,
} from "../screenshots/screenshot-stage";
import { getScreenshotGameTitle } from "../screenshots/screenshot-labels";
import type { ScreenshotCollection } from "../screenshots/use-screenshot-collection";
import { useDate } from "@renderer/hooks";
import { getPrimarySouvenirAchievement } from "@shared";
import type { ProfileScreenshot, ProfileSouvenir } from "@types";

export const DEFAULT_ASPECT = 16 / 9;

const doNothing = () => undefined;

export const stageContext = {
  isFullscreen: true,
  onReady: doNothing,
  onToggleFullscreen: doNothing,
};

export const getShotAspect = ({ width, height }: ProfileScreenshot) =>
  width > 0 && height > 0 ? width / height : null;

interface ViewerSlideProps {
  offset: number;
  aspect: number | null;
  children: ReactNode;
  onAspect: (aspect: number) => void;
}

export function ViewerSlide({
  offset,
  aspect,
  children,
  onAspect,
}: Readonly<ViewerSlideProps>) {
  const mediaRef = useRef<HTMLDivElement>(null);
  const [loadedAspect, setLoadedAspect] = useState<number | null>(null);
  const isActive = offset === 0;
  const shownAspect = aspect ?? loadedAspect ?? DEFAULT_ASPECT;

  useLayoutEffect(() => {
    const element = mediaRef.current;
    if (!element) return;
    const onLoad = ({ target }: Event) => {
      if (target instanceof HTMLImageElement && target.naturalHeight > 0) {
        setLoadedAspect(target.naturalWidth / target.naturalHeight);
      }
    };
    element.addEventListener("load", onLoad, true);
    return () => element.removeEventListener("load", onLoad, true);
  }, []);

  useEffect(() => {
    if (isActive) onAspect(shownAspect);
  }, [isActive, onAspect, shownAspect]);

  return (
    <div
      className="phone-viewer__slide"
      style={
        {
          "--slide-offset": offset,
          "--media-aspect": shownAspect,
        } as CSSProperties
      }
      inert={!isActive}
      data-active={isActive || undefined}
    >
      <div ref={mediaRef} className="phone-viewer__media">
        {children}
      </div>
    </div>
  );
}

interface ShotMediaProps {
  screenshot: ProfileScreenshot;
  onImageError: ScreenshotCollection["lightbox"]["refreshScreenshot"];
}

export function ShotMedia({
  screenshot,
  onImageError,
}: Readonly<ShotMediaProps>) {
  const { t } = useTranslation("screenshots");
  const { formatDate } = useDate();
  const alt = t("screenshot_alt", {
    game: getScreenshotGameTitle(screenshot, t),
    date: formatDate(screenshot.capturedAt),
  });

  return (
    <ScreenshotStage
      screenshot={screenshot}
      item={toScreenshotGalleryItem(screenshot, alt)}
      context={stageContext}
      onImageError={onImageError}
    />
  );
}

interface SouvenirMediaProps {
  souvenir: ProfileSouvenir;
  isHidden: boolean;
}

export function SouvenirMedia({
  souvenir,
  isHidden,
}: Readonly<SouvenirMediaProps>) {
  const { t } = useTranslation("screenshots");
  const [failedUrl, setFailedUrl] = useState<string | null>(null);
  const { imageUrl } = souvenir;
  const alt = getPrimarySouvenirAchievement(souvenir).displayName;

  if (!imageUrl || imageUrl === failedUrl) {
    return (
      <div
        className="screenshot-stage__placeholder"
        role="img"
        aria-label={alt}
      >
        <ImageIcon size={48} />
        <span>{t("image_unavailable")}</span>
      </div>
    );
  }

  return (
    <>
      <img
        className={cn("phone-viewer__image", {
          "phone-viewer__image--hidden": isHidden,
        })}
        src={imageUrl}
        alt={alt}
        draggable={false}
        onError={() => setFailedUrl(imageUrl)}
      />
      {isHidden && (
        <span className="screenshot-stage__spoiler">
          <ShieldIcon size={24} />
          {t("sensitive_content")}
        </span>
      )}
    </>
  );
}
