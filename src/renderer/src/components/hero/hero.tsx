import { useEffect, useState } from "react";
import recapBannerVideo from "@renderer/assets/recap/recap-2026-banner.webm";
import recapBannerPoster from "@renderer/assets/recap/recap-2026-banner-poster.webp";
import "./hero.scss";

const RECAP_URL = "https://hydrarecap.com";
const REDUCED_MOTION_QUERY = "(prefers-reduced-motion: reduce)";

// Follows the OS setting live, so the banner stops as soon as it is turned on.
function useReducedMotion() {
  const [isReduced, setIsReduced] = useState(
    () => window.matchMedia(REDUCED_MOTION_QUERY).matches
  );

  useEffect(() => {
    const query = window.matchMedia(REDUCED_MOTION_QUERY);
    const onChange = () => setIsReduced(query.matches);
    query.addEventListener("change", onChange);
    return () => query.removeEventListener("change", onChange);
  }, []);

  return isReduced;
}

// The Hydra Recap 2026 banner takes the featured game's place on Home. The
// title is part of the video itself, so nothing is drawn on top of it. With
// reduced motion on, the banner's first frame is shown still instead.
export function Hero() {
  const isReducedMotion = useReducedMotion();

  return (
    <button
      type="button"
      onClick={() => window.electron.openExternal(RECAP_URL)}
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
    </button>
  );
}
