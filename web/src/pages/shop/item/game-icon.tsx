import { AppsIcon } from "@primer/octicons-react";
import { PreviewImage } from "@renderer/pages/profile/profile-widgets/registry/preview-image";
import { useGameIconUrl } from "@renderer/pages/profile/profile-widgets/registry/widget-previews";
import type { ShopGame } from "../catalogue/shop-games";
import "./game-icon.scss";

const MAX_FALLBACK_ICON_PX = 16;

interface GameIconProps {
  game: ShopGame;
  size: number;
}

export function GameIcon({ game, size }: Readonly<GameIconProps>) {
  const widgetIcon = useGameIconUrl(game.statsGame);
  const src = widgetIcon ?? game.iconUrl;
  const fallback = <AppsIcon size={Math.min(MAX_FALLBACK_ICON_PX, size)} />;

  return (
    <span className="shop-game-icon" style={{ width: size, height: size }}>
      {src ? (
        <PreviewImage
          src={src}
          className="shop-game-icon__image"
          fallback={fallback}
        />
      ) : (
        fallback
      )}
    </span>
  );
}
