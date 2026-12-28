import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { XIcon } from "@primer/octicons-react";
import { Button, Modal } from "@renderer/components";
import { CoinIcon } from "@renderer/components/gamification";
import { useFormat } from "@renderer/hooks";
import { buildProfilePath } from "@shared";
import { totalPrice, type ShopItem } from "../catalogue/shop-model";
import { ItemArt } from "../item/item-art";
import { PriceTicket } from "../item/price-ticket";
import { useShop } from "../shop-context";
import "./checkout-modal.scss";

const LINE_AVATAR_PX = 32;

interface CheckoutModalProps {
  visible: boolean;
  lines: readonly ShopItem[];
  userId: string;
  onClose: () => void;
}

export function CheckoutModal({
  visible,
  lines,
  userId,
  onClose,
}: Readonly<CheckoutModalProps>) {
  const { t } = useTranslation("shop");
  const navigate = useNavigate();
  const { formatNumber } = useFormat();
  const { coins, games, isBusy, removeFromCart, buy } = useShop();
  const total = totalPrice(lines);
  const isShort = coins !== null && coins < total;

  const sourceOf = (item: ShopItem) => {
    if (item.kind === "frame") {
      return t("line_frame", { collection: item.collection.title });
    }
    return (
      (item.game && games.get(item.game)?.name) || t("kicker_hydra_widget")
    );
  };

  return (
    <Modal
      visible={visible}
      title={t("checkout_title")}
      description={t("checkout_text")}
      className="shop-checkout"
      onClose={onClose}
    >
      <div className="shop-checkout__content">
        <ul className="shop-checkout__lines">
          {lines.map((item) => {
            const removeLabel = t("remove_named", { name: item.name });
            return (
              <li key={item.id}>
                <span className="shop-checkout__thumb">
                  <ItemArt item={item} avatarSize={LINE_AVATAR_PX} />
                </span>
                <span className="shop-checkout__name">
                  <b>{item.name}</b>
                  <small>{sourceOf(item)}</small>
                </span>
                <span className="shop-checkout__price">
                  <CoinIcon />
                  {formatNumber(item.price ?? 0)}
                </span>
                <button
                  type="button"
                  className="shop-checkout__remove"
                  title={removeLabel}
                  aria-label={removeLabel}
                  disabled={isBusy}
                  onClick={() => {
                    removeFromCart(item.id);
                    if (lines.length === 1) onClose();
                  }}
                >
                  <XIcon size={16} />
                </button>
              </li>
            );
          })}
        </ul>
        {coins !== null && (
          <PriceTicket label={t("total")} price={total} coins={coins} />
        )}
        {isShort && <p className="shop-checkout__hint">{t("short_hint")}</p>}
        <div className="shop-checkout__actions">
          <Button theme="outline" disabled={isBusy} onClick={onClose}>
            {t("keep_browsing")}
          </Button>
          {isShort ? (
            <Button
              onClick={() => navigate(buildProfilePath(userId, "missions"))}
            >
              {t("see_missions")}
            </Button>
          ) : (
            <Button
              disabled={isBusy || coins === null || lines.length === 0}
              data-track="shop_checkout"
              onClick={() => void buy(lines)}
            >
              <CoinIcon />
              {t("buy_all_for", {
                count: lines.length,
                price: formatNumber(total),
              })}
            </Button>
          )}
        </div>
      </div>
    </Modal>
  );
}
