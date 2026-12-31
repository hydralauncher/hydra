import cn from "classnames";
import { useTranslation } from "react-i18next";
import { CloudIcon } from "@primer/octicons-react";
import { CoinIcon } from "@renderer/components/gamification";
import { useFormat } from "@renderer/hooks";
import { sizeLabel } from "@renderer/pages/profile/profile-widgets/layout/grid-model";
import type { ShopItem } from "../catalogue/shop-model";
import { useShop } from "../shop-context";
import { ItemArt } from "./item-art";
import "./shop-card.scss";

const CARD_AVATAR_PX = 86;
const WIDE_WIDGET_COLUMNS = 4;

function CardTag({ item }: Readonly<{ item: ShopItem }>) {
  const { t } = useTranslation(["shop", "user_profile"]);
  const { inCart, games, areSavesKnown } = useShop();

  if (inCart.has(item.id)) {
    return (
      <span className="shop-card__tag shop-card__tag--cart">
        {t("tag_in_cart")}
      </span>
    );
  }
  if (item.kind === "frame") {
    if (item.frame.isEquipped) {
      return <span className="shop-card__tag">{t("tag_equipped")}</span>;
    }
    if (item.isOwned) {
      return <span className="shop-card__tag">{t("tag_owned")}</span>;
    }
    return item.isNew ? (
      <span className="shop-card__tag">{t("tag_new")}</span>
    ) : null;
  }
  if (item.isOnProfile) {
    return <span className="shop-card__tag">{t("tag_on_profile")}</span>;
  }
  if (item.isCloudOnly) {
    return (
      <span className="shop-card__tag shop-card__tag--cloud">
        <CloudIcon size={12} />
        {t("widget_cloud_tag", { ns: "user_profile" })}
      </span>
    );
  }
  if (item.game && areSavesKnown && !games.get(item.game)?.hasSave) {
    return (
      <span className="shop-card__tag shop-card__tag--example">
        {t("tag_example")}
      </span>
    );
  }
  return null;
}

function CardPrice({ item }: Readonly<{ item: ShopItem }>) {
  const { t } = useTranslation("shop");
  const { formatNumber } = useFormat();
  const { inCart } = useShop();

  if (item.isOwned) {
    return <span className="shop-card__price">{t("price_owned")}</span>;
  }
  if (item.kind !== "frame" && item.isCloudOnly) {
    return (
      <span className="shop-card__price shop-card__price--cloud">
        Hydra Cloud
      </span>
    );
  }
  if (item.price === null) {
    return <span className="shop-card__price">{t("price_free")}</span>;
  }
  return (
    <span className="shop-card__price shop-card__price--coins">
      <CoinIcon size={14} />
      {inCart.has(item.id)
        ? t("price_in_cart", { price: formatNumber(item.price) })
        : formatNumber(item.price)}
    </span>
  );
}

export function ShopCard({ item }: Readonly<{ item: ShopItem }>) {
  const { t } = useTranslation("shop");
  const { games, inCart, openItem } = useShop();
  const gameName = item.game ? games.get(item.game)?.name : null;

  let kicker = t("kicker_hydra_widget");
  if (item.kind === "game-widget") {
    kicker = t("kicker_game_widget", { game: gameName });
  } else if (item.kind === "frame") {
    kicker = t("kicker_frame", {
      collection: item.collection.title,
      author: item.collection.author.name,
    });
  }

  let detail: string;
  if (item.kind !== "frame") detail = sizeLabel(item.size.w, item.size.h);
  else if (item.frame.assetType === "VIDEO") detail = t("frame_animated");
  else detail = t("frame_static");

  return (
    <button
      type="button"
      className={cn("shop-card", {
        "shop-card--in-cart": inCart.has(item.id),
        "shop-card--wide":
          item.kind === "game-widget" && item.size.w >= WIDE_WIDGET_COLUMNS,
        "shop-card--cloud": item.kind !== "frame" && item.isCloudOnly,
      })}
      data-track="shop_item"
      onClick={() => openItem(item)}
    >
      <span className="shop-card__art">
        <ItemArt item={item} avatarSize={CARD_AVATAR_PX} />
        <CardTag item={item} />
        <span className="shop-card__detail">{detail}</span>
      </span>
      <span className="shop-card__text">
        <b title={item.name}>{item.name}</b>
        <span className="shop-card__kicker" title={kicker}>
          {kicker}
        </span>
        <CardPrice item={item} />
      </span>
    </button>
  );
}
