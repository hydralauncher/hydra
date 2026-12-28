import { forwardRef } from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import { ShoppingCart } from "lucide-react";
import { Button } from "@renderer/components";
import { CoinIcon } from "@renderer/components/gamification";
import { useFormat } from "@renderer/hooks";
import "./cart-button.scss";

interface CartButtonProps {
  count: number;
  total: number;
  onClick: () => void;
}

export const CartButton = forwardRef<
  HTMLButtonElement,
  Readonly<CartButtonProps>
>(function CartButton({ count, total, onClick }, ref) {
  const { t } = useTranslation("shop");
  const { formatNumber } = useFormat();
  const label = count
    ? t("cart_label", { count, total: formatNumber(total) })
    : t("cart_empty_label");

  return (
    <Button
      ref={ref}
      theme={count ? "primary" : "outline"}
      className={cn("shop-cart-button", { "shop-cart-button--filled": count })}
      data-track="shop_cart"
      title={label}
      aria-label={label}
      onClick={onClick}
    >
      <ShoppingCart size={18} />
      {count > 0 && (
        <>
          <span className="shop-cart-button__total">
            <CoinIcon />
            {formatNumber(total)}
          </span>
          <span className="shop-cart-button__count">{count}</span>
        </>
      )}
    </Button>
  );
});
