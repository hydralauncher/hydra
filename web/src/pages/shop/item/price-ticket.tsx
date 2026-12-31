import cn from "classnames";
import { useTranslation } from "react-i18next";
import { CoinIcon } from "@renderer/components/gamification";
import { useFormat } from "@renderer/hooks";
import { SpinningCoin, useCoinSpin } from "./spinning-coin";
import "./price-ticket.scss";

interface PriceTicketProps {
  label: string;
  price: number;
  coins: number;
}

export function PriceTicket({
  label,
  price,
  coins,
}: Readonly<PriceTicketProps>) {
  const { t } = useTranslation("shop");
  const { formatNumber } = useFormat();
  const { coinRef, spin } = useCoinSpin();
  const left = coins - price;
  const isShort = left < 0;

  return (
    <dl className="shop-ticket">
      <div className="shop-ticket__top">
        <div className="shop-ticket__row">
          <dt>{label}</dt>
          <dd>
            <CoinIcon />
            {formatNumber(price)}
          </dd>
        </div>
        <div className="shop-ticket__row">
          <dt>{t("current_balance")}</dt>
          <dd>
            <CoinIcon />
            {formatNumber(coins)}
          </dd>
        </div>
      </div>
      <div
        className="shop-ticket__row shop-ticket__bottom"
        onPointerEnter={spin}
      >
        <dt>{t(isShort ? "short_by" : "balance_after")}</dt>
        <dd className={cn({ "shop-ticket__short": isShort })}>
          <SpinningCoin coinRef={coinRef} />
          {formatNumber(Math.abs(left))}
        </dd>
      </div>
    </dl>
  );
}
