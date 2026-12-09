import recapBannerVideo from "@renderer/assets/recap/recap-2026-banner.webm";
import recapBannerPoster from "@renderer/assets/recap/recap-2026-banner-poster.webp";
import "./hero.scss";

const RECAP_URL = "https://hydrarecap.com";

// The Hydra Recap 2026 banner takes the featured game's place on Home. The
// title is part of the video itself, so nothing is drawn on top of it.
export function Hero() {
  return (
    <button
      type="button"
      onClick={() => window.electron.openExternal(RECAP_URL)}
      className="hero"
      aria-label="Hydra Recap 2026"
    >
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
    </button>
  );
}
