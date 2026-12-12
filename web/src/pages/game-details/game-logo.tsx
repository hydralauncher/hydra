import type { Game, ShopDetailsWithAssets } from "@types";

interface GameLogoProps {
  game: Game | null;
  shopDetails: ShopDetailsWithAssets | null;
}

const getImageWithCustomPriority = (
  customUrl: string | null | undefined,
  originalUrl: string | null | undefined,
  fallbackUrl?: string | null | undefined
) => {
  return customUrl || originalUrl || fallbackUrl || "";
};

export function GameLogo({ game, shopDetails }: Readonly<GameLogoProps>) {
  const isCustomGame = game?.shop === "custom";

  const logoImage = isCustomGame
    ? game?.logoImageUrl || ""
    : getImageWithCustomPriority(
        game?.customLogoImageUrl,
        shopDetails?.assets?.logoImageUrl
      );

  const title = game?.title || shopDetails?.name || "";

  // The logo is the page's title, so it is the h1 (the image's alt names it).
  if (logoImage) {
    return (
      <h1 className="game-details__game-logo-heading">
        <img src={logoImage} className="game-details__game-logo" alt={title} />
      </h1>
    );
  }

  return <h1 className="game-details__game-logo-text">{title}</h1>;
}
