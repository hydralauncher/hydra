import { ImageIcon } from "@primer/octicons-react";
import type { ReactNode } from "react";
import { useEffect, useRef, useState } from "react";
import { Link, type LinkProps } from "react-router";
import type { CatalogueImages } from "@types";

import {
  isAnimatedCoverCandidate,
  useAnimatedSourceWarmup,
  useAppSelector,
  useCatalogueImage,
  useCoverPoster,
} from "@renderer/hooks";
import {
  getCatalogueImageSrcSet,
  pickCatalogueImageUrl,
} from "@renderer/helpers/catalogue-images";
import { getVerticalCoverCardImageSources } from "./vertical-cover-card-image-sources";

import "./vertical-cover-card.scss";

const COVER_DISPLAY_WIDTH = 300;
const DEFAULT_DEVICE_PIXEL_RATIO = 1;

/**
 * A game cover that links to `to`, or a plain cover without it. Extra actions
 * go beside it, not inside.
 */
export interface VerticalCoverCardProps extends Omit<LinkProps, "to"> {
  to?: LinkProps["to"];
  gameTitle: string;
  coverImageUrls: readonly (string | null | undefined)[];
  catalogueImages?: CatalogueImages;
  children?: ReactNode;
  useClassicsLayout?: boolean;
  classicsCoverUrl?: string | null;
  showTitleTooltip?: boolean;
}

export function VerticalCoverCard({
  to,
  gameTitle,
  coverImageUrls,
  catalogueImages,
  children,
  useClassicsLayout = false,
  classicsCoverUrl,
  showTitleTooltip = true,
  className,
  onMouseEnter,
  onMouseLeave,
  ...linkProps
}: Readonly<VerticalCoverCardProps>) {
  const imageSources = getVerticalCoverCardImageSources(coverImageUrls);
  const imageSourcesKey = imageSources.join("\u0000");
  const [imageIndex, setImageIndex] = useState(0);
  const [isHovered, setIsHovered] = useState(false);
  const [failedOriginalUrl, setFailedOriginalUrl] = useState<string | null>(
    null
  );
  const failedImageSourcesRef = useRef(new Set<string>());
  const cardRef = useRef<HTMLAnchorElement & HTMLDivElement>(null);
  const [cardWidth, setCardWidth] = useState(COVER_DISPLAY_WIDTH);
  const coverImageUrl = imageSources[imageIndex];
  const isClassicsCover =
    useClassicsLayout ||
    Boolean(coverImageUrl && coverImageUrl === classicsCoverUrl?.trim());
  const userPreferences = useAppSelector(
    (state) => state.userPreferences.value
  );
  const autoplayAnimatedArtwork =
    userPreferences?.autoplayAnimatedArtwork ?? false;
  const catalogueImage = useCatalogueImage(
    isClassicsCover ? null : coverImageUrl,
    catalogueImages
  );
  const coverVariants = catalogueImage.variants;
  const isVariantTooSmall = coverVariants
    ? Math.max(...coverVariants.widths) <
      cardWidth *
        (globalThis.window?.devicePixelRatio ?? DEFAULT_DEVICE_PIXEL_RATIO)
    : false;
  const usesOriginal = isVariantTooSmall && failedOriginalUrl !== coverImageUrl;
  const isAnimatedCover =
    !coverVariants && isAnimatedCoverCandidate(coverImageUrl);
  const coverPoster = useCoverPoster(coverImageUrl, isAnimatedCover);
  const shouldHoldFrame =
    isAnimatedCover && !isHovered && !autoplayAnimatedArtwork;
  const isAwaitingPoster = shouldHoldFrame && coverPoster === undefined;

  useAnimatedSourceWarmup(
    coverImageUrl,
    isAnimatedCover && !autoplayAnimatedArtwork && Boolean(coverPoster)
  );
  const displayCoverUrl =
    (shouldHoldFrame && coverPoster ? coverPoster : coverImageUrl) ?? undefined;

  useEffect(() => {
    const card = cardRef.current;
    if (!card) return;

    const measure = () => {
      if (card.clientWidth > 0) setCardWidth(card.clientWidth);
    };

    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(card);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    failedImageSourcesRef.current.clear();
    setImageIndex(0);
    setFailedOriginalUrl(null);
  }, [imageSourcesKey]);

  const handleImageError = () => {
    if (usesOriginal && coverImageUrl) {
      setFailedOriginalUrl(coverImageUrl);
      return;
    }

    if (catalogueImage.markFailed()) return;

    if (!coverImageUrl || failedImageSourcesRef.current.has(coverImageUrl)) {
      return;
    }

    failedImageSourcesRef.current.add(coverImageUrl);
    setImageIndex((currentIndex) => currentIndex + 1);
  };

  const renderCoverMedia = () => {
    if (isAwaitingPoster) {
      return <div className="vertical-cover-card__placeholder" />;
    }

    if (!displayCoverUrl) {
      return (
        <div className="vertical-cover-card__placeholder">
          <ImageIcon size={48} />
        </div>
      );
    }

    if (isClassicsCover) {
      return (
        <div className="vertical-cover-card__classics-cover">
          <img
            src={displayCoverUrl}
            alt=""
            aria-hidden="true"
            className="vertical-cover-card__classics-backdrop"
            loading="lazy"
            decoding="async"
            onError={handleImageError}
          />
          <img
            src={displayCoverUrl}
            alt={gameTitle}
            className="vertical-cover-card__classics-image"
            loading="lazy"
            decoding="async"
            onError={handleImageError}
          />
        </div>
      );
    }

    return (
      <img
        src={
          coverVariants && !usesOriginal
            ? pickCatalogueImageUrl(coverVariants, COVER_DISPLAY_WIDTH)
            : displayCoverUrl
        }
        srcSet={
          coverVariants && !usesOriginal
            ? getCatalogueImageSrcSet(coverVariants)
            : undefined
        }
        sizes={
          coverVariants && !usesOriginal
            ? `auto, ${COVER_DISPLAY_WIDTH}px`
            : undefined
        }
        style={catalogueImage.placeholderStyle}
        alt={gameTitle}
        className="vertical-cover-card__image"
        loading="lazy"
        decoding="async"
        onLoad={catalogueImage.markLoaded}
        onError={handleImageError}
      />
    );
  };

  const cardClassName = [
    "vertical-cover-card",
    isClassicsCover && "vertical-cover-card--classics",
    !to && "vertical-cover-card--static",
    className,
  ]
    .filter(Boolean)
    .join(" ");

  if (!to) {
    return (
      <div
        ref={cardRef}
        className={cardClassName}
        onMouseEnter={() => setIsHovered(true)}
        onMouseLeave={() => setIsHovered(false)}
      >
        {children}
        {renderCoverMedia()}
      </div>
    );
  }

  return (
    <Link
      data-track="game_card"
      {...linkProps}
      to={to}
      ref={cardRef}
      className={cardClassName}
      aria-label={linkProps["aria-label"] ?? gameTitle}
      title={showTitleTooltip ? (linkProps.title ?? gameTitle) : undefined}
      onMouseEnter={(event) => {
        setIsHovered(true);
        onMouseEnter?.(event);
      }}
      onMouseLeave={(event) => {
        setIsHovered(false);
        onMouseLeave?.(event);
      }}
    >
      {children}
      {renderCoverMedia()}
    </Link>
  );
}
