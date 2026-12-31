import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { ImageIcon } from "@primer/octicons-react";
import cn from "classnames";

import { useScreenshotSpoiler } from "../screenshots/use-screenshot-spoiler";
import { useSensitiveScreenshot } from "../screenshots/use-sensitive-screenshot";
import { useReducedMotion } from "@renderer/hooks/use-reduced-motion";
import type { Capture } from "@renderer/pages/profile/profile-content/showcase/capture-model";
import type { ProfileSouvenir } from "@types";

import { useLoadMoreAhead } from "./use-load-more-ahead";
import { usePositionLabel } from "./viewer-bars";

const DOT_COUNT = 5;
const THUMBNAIL_WIDTH = 72;
const THUMBNAIL_PITCH = 76;
const STRIP_GUTTER = 16;
const SPARE_THUMBNAILS = 4;

const getOffset = (index: number) => STRIP_GUTTER + index * THUMBNAIL_PITCH;

function ViewerDots({
  index,
  count,
}: Readonly<{ index: number; count: number }>) {
  const first = Math.min(
    Math.max(0, index - Math.floor(DOT_COUNT / 2)),
    Math.max(0, count - DOT_COUNT)
  );
  const length = Math.min(count, DOT_COUNT);

  return (
    <div className="phone-viewer__dots" aria-hidden="true">
      {Array.from({ length }, (_, position) => (
        <span
          key={first + position}
          data-current={first + position === index || undefined}
        />
      ))}
    </div>
  );
}

interface ThumbnailProps {
  capture: Capture;
  index: number;
  label: string;
  isCurrent: boolean;
  isCovered: boolean;
  onSelect: (index: number) => void;
}

function Thumbnail({
  capture,
  index,
  label,
  isCurrent,
  isCovered,
  onSelect,
}: Readonly<ThumbnailProps>) {
  const [failedUrl, setFailedUrl] = useState<string | null>(null);
  const url =
    capture.source === "shots"
      ? (capture.item.thumbnailUrl ?? capture.item.imageUrl)
      : capture.item.imageUrl;

  return (
    <button
      type="button"
      className="phone-viewer__thumbnail"
      style={{ left: getOffset(index) }}
      aria-label={label}
      aria-current={isCurrent || undefined}
      onClick={() => onSelect(index)}
    >
      <span>
        {url && url !== failedUrl ? (
          <img
            className={cn({ "phone-viewer__thumbnail-cover": isCovered })}
            src={url}
            alt=""
            draggable={false}
            decoding="async"
            onError={() => setFailedUrl(url)}
          />
        ) : (
          <ImageIcon size={16} />
        )}
      </span>
    </button>
  );
}

function ShotThumbnail(props: Readonly<Omit<ThumbnailProps, "isCovered">>) {
  const { source, item } = props.capture;
  const screenshot = source === "shots" ? item : null;
  const { isHidden: isSpoiler } = useScreenshotSpoiler(screenshot);
  const { isHidden: isSensitive } = useSensitiveScreenshot(screenshot);
  return <Thumbnail {...props} isCovered={isSpoiler || isSensitive} />;
}

interface ViewerStripProps {
  items: Capture[];
  index: number;
  total: number | null;
  needsContentWarning?: (souvenir: ProfileSouvenir) => boolean;
  onSelect: (index: number) => void;
  onLoadMore?: () => unknown;
}

export function ViewerStrip({
  items,
  index,
  total,
  needsContentWarning,
  onSelect,
  onLoadMore,
}: Readonly<ViewerStripProps>) {
  const stripRef = useRef<HTMLDivElement>(null);
  const isPlacedRef = useRef(false);
  const isReducedMotion = useReducedMotion();
  const getPositionLabel = usePositionLabel(total);
  const [range, setRange] = useState({ first: index, last: index });

  useLoadMoreAhead(range.last - 1, items.length, onLoadMore);

  useEffect(() => {
    const strip = stripRef.current;
    if (!strip) return;
    const update = () => {
      const { scrollLeft, clientWidth } = strip;
      const first = Math.floor(scrollLeft / THUMBNAIL_PITCH);
      const last = Math.ceil((scrollLeft + clientWidth) / THUMBNAIL_PITCH);
      setRange((current) =>
        current.first === first && current.last === last
          ? current
          : { first, last }
      );
    };
    update();
    strip.addEventListener("scroll", update, { passive: true });
    const observer = new ResizeObserver(update);
    observer.observe(strip);
    return () => {
      strip.removeEventListener("scroll", update);
      observer.disconnect();
    };
  }, []);

  useLayoutEffect(() => {
    const strip = stripRef.current;
    if (!strip) return;
    strip.scrollTo({
      left: getOffset(index) + (THUMBNAIL_WIDTH - strip.clientWidth) / 2,
      behavior: isPlacedRef.current && !isReducedMotion ? "smooth" : "instant",
    });
    isPlacedRef.current = true;
  }, [index, isReducedMotion]);

  const firstShown = Math.max(0, range.first - SPARE_THUMBNAILS);

  return (
    <>
      <ViewerDots index={index} count={items.length} />
      <div ref={stripRef} className="phone-viewer__strip">
        <div style={{ width: getOffset(items.length) + STRIP_GUTTER }}>
          {items
            .slice(firstShown, range.last + SPARE_THUMBNAILS)
            .map((capture, position) => {
              const itemIndex = firstShown + position;
              const props = {
                capture,
                index: itemIndex,
                label: getPositionLabel(itemIndex + 1),
                isCurrent: itemIndex === index,
                onSelect,
              };
              return capture.source === "shots" ? (
                <ShotThumbnail key={capture.key} {...props} />
              ) : (
                <Thumbnail
                  key={capture.key}
                  {...props}
                  isCovered={
                    itemIndex !== index &&
                    Boolean(needsContentWarning?.(capture.item))
                  }
                />
              );
            })}
        </div>
      </div>
    </>
  );
}
