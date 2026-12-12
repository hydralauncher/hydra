import recapBannerVideo from "@renderer/assets/recap/recap-2026-banner.webm";
import recapBannerPoster from "@renderer/assets/recap/recap-2026-banner-poster.webp";
import { useReducedMotion } from "@renderer/hooks/use-reduced-motion";
import "./hero.scss";

const RECAP_URL = "https://hydrarecap.com";

// The Hydra Recap 2026 banner takes the featured game's place on Home. The
// title is part of the video itself, so nothing is drawn on top of it. With
// reduced motion, the poster stays.
export function Hero() {
  const isReducedMotion = useReducedMotion();

  return (
    <a
      data-track="home_hero"
      href={RECAP_URL}
      target="_blank"
      rel="noopener noreferrer"
      className="hero"
      aria-label="Hydra Recap 2026"
    >
      {isReducedMotion ? (
        <img
          src={recapBannerPoster}
          alt=""
          className="hero__media"
          aria-hidden="true"
        />
      ) : (
        <video
          src={recapBannerVideo}
          poster={recapBannerPoster}
          className="hero__media"
          autoPlay
          loop
          muted
          playsInline
          preload="auto"
          aria-hidden="true"
        />
      )}
    </a>
  );
}
