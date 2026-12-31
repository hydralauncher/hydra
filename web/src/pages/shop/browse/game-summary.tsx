import cn from "classnames";
import { useTranslation } from "react-i18next";
import type { ShopGame } from "../catalogue/shop-games";
import { useShop } from "../shop-context";
import "./game-summary.scss";

export const useGameContents = () => {
  const { t } = useTranslation("shop");
  return (game: ShopGame) =>
    [
      game.widgetCount > 0 && t("widget_count", { count: game.widgetCount }),
      game.frameCount > 0 && t("frame_count", { count: game.frameCount }),
    ].filter((part): part is string => Boolean(part));
};

const useIsSaveMissing = (game: ShopGame) => {
  const { areSavesKnown } = useShop();
  return game.widgetCount > 0 && areSavesKnown && !game.hasSave;
};

export function GameSummary({ game }: Readonly<{ game: ShopGame }>) {
  const { t } = useTranslation("shop");
  const contentsOf = useGameContents();
  const isSaveMissing = useIsSaveMissing(game);
  let status: string | null = null;
  if (game.hasSave) status = t("your_save");
  else if (isSaveMissing) status = t("no_save");
  else if (game.isMine) status = t("in_library");

  return (
    <>
      {status && (
        <i
          className={cn("shop-game-dot", {
            "shop-game-dot--off": isSaveMissing,
          })}
        />
      )}
      {[...(status ? [status] : []), ...contentsOf(game)].join(" · ")}
    </>
  );
}

export function GameNotice({ game }: Readonly<{ game: ShopGame }>) {
  const { t } = useTranslation("shop");
  if (!useIsSaveMissing(game)) return null;

  return (
    <div className="shop-game-notice">
      <b>{t("no_save_title", { game: game.name })}</b>
      <span>{t("no_save_text")}</span>
    </div>
  );
}
