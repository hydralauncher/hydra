import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { Button, Modal } from "@renderer/components";
import { CoinIcon, FramedAvatar } from "@renderer/components/gamification";
import { useFormat, useUserDetails } from "@renderer/hooks";
import { useSubscription } from "@renderer/hooks/use-subscription";
import { sizeLabel } from "@renderer/pages/profile/profile-widgets/layout/grid-model";
import { WidgetMini } from "@renderer/pages/profile/profile-widgets/registry/widget-mini";
import { widgetSpec } from "@renderer/pages/profile/profile-widgets/registry/widget-registry";
import { buildProfilePath } from "@shared";
import type {
  ShopFrameItem,
  ShopItem,
  ShopWidgetItem,
} from "../catalogue/shop-model";
import { useShop } from "../shop-context";
import { GameIcon } from "./game-icon";
import { LiveWidget } from "./live-widget";
import { PriceTicket } from "./price-ticket";
import "./item-modal.scss";

const PREVIEW_AVATAR_PX = 95;

type PreviewSource = "save" | "example";

function CloseButton({ onClose }: Readonly<{ onClose: () => void }>) {
  const { t } = useTranslation("shop");
  return (
    <Button theme="outline" onClick={onClose}>
      {t("close")}
    </Button>
  );
}

interface PartProps<T extends ShopItem> {
  item: T;
  userId: string;
  onClose: () => void;
}

function Facts({
  facts,
}: Readonly<{ facts: readonly (readonly [string, string])[] }>) {
  return (
    <dl className="shop-item-modal__facts">
      {facts.map(([label, value]) => (
        <div key={label}>
          <dt>{label}</dt>
          <dd>{value}</dd>
        </div>
      ))}
    </dl>
  );
}

function BuyActions({
  item,
  price,
  onClose,
}: Readonly<{ item: ShopItem; price: number; onClose: () => void }>) {
  const { t } = useTranslation("shop");
  const navigate = useNavigate();
  const { userDetails } = useUserDetails();
  const { formatNumber } = useFormat();
  const { coins, inCart, isBusy, addToCart, removeFromCart, buy } = useShop();
  const isShort = coins !== null && coins < price;

  return (
    <>
      {inCart.has(item.id) ? (
        <Button
          theme="outline"
          disabled={isBusy}
          onClick={() => removeFromCart(item.id)}
        >
          {t("remove_from_cart")}
        </Button>
      ) : (
        <Button
          theme="outline"
          disabled={isBusy}
          data-track="shop_cart_add"
          onClick={(event) => {
            const box = event.currentTarget.getBoundingClientRect();
            addToCart([item], {
              x: event.clientX || box.left + box.width / 2,
              y: event.clientY || box.top + box.height / 2,
            });
            onClose();
          }}
        >
          {t("add_to_cart")}
        </Button>
      )}
      {isShort ? (
        <Button
          onClick={() =>
            userDetails &&
            navigate(buildProfilePath(userDetails.id, "missions"))
          }
        >
          {t("see_missions")}
        </Button>
      ) : (
        <Button
          disabled={isBusy || coins === null}
          data-track="shop_buy"
          onClick={() => void buy([item])}
        >
          <CoinIcon />
          {t("buy_for_coins", { price: formatNumber(price) })}
        </Button>
      )}
    </>
  );
}

function FrameDetails({ item, onClose }: Readonly<PartProps<ShopFrameItem>>) {
  const { t } = useTranslation("shop");
  const { coins, profile, isBusy, equip } = useShop();
  const { frame, collection, price } = item;
  const isForSale = !frame.isOwned && price !== null;

  return (
    <>
      <div className="shop-item-modal__preview">
        <div className="shop-item-modal__profile">
          <FramedAvatar
            size={PREVIEW_AVATAR_PX}
            frame={frame}
            src={profile.profileImageUrl}
            alt={profile.displayName}
          />
          <span>
            <b>{profile.displayName}</b>
            <small>{t("on_your_profile")}</small>
          </span>
        </div>
      </div>
      <Facts
        facts={[
          [
            t("fact_type"),
            t(frame.assetType === "VIDEO" ? "frame_animated" : "frame_static"),
          ],
          [t("fact_artist"), collection.author.name],
          [t("fact_shows_on"), t("frame_shows_on")],
        ]}
      />
      {isForSale && coins !== null && (
        <PriceTicket label={t("price")} price={price} coins={coins} />
      )}
      <div className="shop-item-modal__actions">
        {isForSale ? (
          <BuyActions item={item} price={price} onClose={onClose} />
        ) : (
          <>
            <CloseButton onClose={onClose} />
            <Button
              theme={frame.isEquipped ? "outline" : "primary"}
              disabled={isBusy}
              data-track="shop_equip"
              onClick={() => void equip(frame.isEquipped ? null : frame.key)}
            >
              {t(frame.isEquipped ? "remove" : "equip")}
            </Button>
          </>
        )}
      </div>
    </>
  );
}

function SaveNotice({ gameName }: Readonly<{ gameName: string }>) {
  const { t } = useTranslation("shop");
  const { areSavesKnown } = useShop();
  return (
    <div className="shop-item-modal__notice">
      {areSavesKnown && <b>{t("no_save_title", { game: gameName })}</b>}
      <span>{t(areSavesKnown ? "no_save_text" : "saves_unknown")}</span>
    </div>
  );
}

function WidgetPreview({
  item,
  userId,
  source,
}: Readonly<{
  item: ShopWidgetItem;
  userId: string;
  source: PreviewSource;
}>) {
  const { t } = useTranslation("shop");
  const { overview } = useShop();
  if (source === "save" && overview) {
    return (
      <LiveWidget type={item.widget} overview={overview} ownerId={userId} />
    );
  }
  return (
    <span className="shop-item-modal__example">
      <WidgetMini type={item.widget} />
      <span aria-hidden="true">{t("example_mark")}</span>
    </span>
  );
}

function WidgetDetails({
  item,
  userId,
  onClose,
}: Readonly<PartProps<ShopWidgetItem>>) {
  const { t } = useTranslation("shop");
  const navigate = useNavigate();
  const { hasActiveSubscription } = useUserDetails();
  const { showHydraCloudModal } = useSubscription();
  const { games, overview, coins, isBusy, addWidget } = useShop();
  const game = item.game ? (games.get(item.game) ?? null) : null;
  const hasSave = !game || game.hasSave;
  const isCloudLocked = item.isCloudOnly && !hasActiveSubscription;
  const canShowLive = overview !== null && hasSave && !isCloudLocked;
  const [picked, setPicked] = useState<PreviewSource>("save");
  const source: PreviewSource = canShowLive ? picked : "example";
  const isShown = item.isOnProfile && item.isSingleton;
  const spec = widgetSpec(item.widget);

  const isForSale =
    item.price !== null && !item.isOwned && !isShown && !isCloudLocked;

  const facts: (readonly [string, string])[] = [
    [t("fact_size"), spec.sizes.map(([w, h]) => sizeLabel(w, h)).join(", ")],
  ];
  if (game) facts.push([t("fact_reads"), t("reads_save", { game: game.name })]);
  if (item.isSingleton) facts.push([t("fact_limit"), t("one_per_profile")]);

  const sources: readonly (readonly [PreviewSource, string])[] = [
    ["save", t(game ? "preview_save" : "preview_yours")],
    ["example", t("preview_example")],
  ];

  let action = (
    <Button
      disabled={isBusy || !hasSave}
      data-track="shop_widget_add"
      onClick={() => void addWidget(item)}
    >
      {t("add_to_profile")}
    </Button>
  );
  if (isShown) {
    action = (
      <Button onClick={() => navigate(buildProfilePath(userId))}>
        {t("see_on_profile")}
      </Button>
    );
  } else if (isCloudLocked) {
    action = (
      <Button
        theme="cloud"
        onClick={() => {
          onClose();
          showHydraCloudModal("customization");
        }}
      >
        {t("get_cloud")}
      </Button>
    );
  } else if (item.price !== null && !item.isOwned) {
    action = <BuyActions item={item} price={item.price} onClose={onClose} />;
  }

  return (
    <>
      <div
        className="shop-item-modal__sources"
        role="radiogroup"
        aria-label={t("preview")}
      >
        {sources.map(([value, label]) => (
          <button
            key={value}
            type="button"
            role="radio"
            aria-checked={source === value}
            disabled={value === "save" && !canShowLive}
            onClick={() => setPicked(value)}
          >
            {label}
          </button>
        ))}
      </div>
      <div className="shop-item-modal__preview">
        <WidgetPreview item={item} userId={userId} source={source} />
        {game && (
          <span className="shop-item-modal__label">
            {t(source === "save" ? "your_save" : "preview_example")}
          </span>
        )}
      </div>
      <p className="shop-item-modal__text">{item.description}</p>
      {game && !hasSave && <SaveNotice gameName={game.name} />}
      <Facts facts={facts} />
      {item.price !== null && !item.isOwned && coins !== null && (
        <PriceTicket label={t("price")} price={item.price} coins={coins} />
      )}
      <div className="shop-item-modal__actions">
        {!isForSale && <CloseButton onClose={onClose} />}
        {action}
      </div>
    </>
  );
}

interface ItemModalProps {
  item: ShopItem | null;
  userId: string;
  onClose: () => void;
}

export function ItemModal({ item, userId, onClose }: Readonly<ItemModalProps>) {
  const { t } = useTranslation("shop");
  const { games } = useShop();
  const game = item?.game ? games.get(item.game) : null;

  let subtitle = t("kicker_hydra_widget");
  if (game) subtitle = game.name;
  else if (item?.kind === "frame") subtitle = item.collection.title;

  return (
    <Modal
      visible={item !== null}
      title={item?.name}
      description={
        <span className="shop-item-modal__subtitle">
          {game && <GameIcon game={game} size={16} />}
          {subtitle}
        </span>
      }
      className="shop-item-modal"
      onClose={onClose}
    >
      <div className="shop-item-modal__content">
        {item?.kind === "frame" && (
          <FrameDetails item={item} userId={userId} onClose={onClose} />
        )}
        {item && item.kind !== "frame" && (
          <WidgetDetails
            key={item.id}
            item={item}
            userId={userId}
            onClose={onClose}
          />
        )}
      </div>
    </Modal>
  );
}
