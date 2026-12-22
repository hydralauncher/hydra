import { useContext } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";

import { HeroPanelActions } from "./hero-panel-actions";
import { HeroPanelPlaytime } from "./hero-panel-playtime";

import { gameDetailsContext } from "@renderer/context";
import "./hero-panel.scss";

export interface HeroPanelProps {
  /** Resting under the header while the page scrolls (see useStuck). */
  isStuck?: boolean;
}

export function HeroPanel({ isStuck = false }: Readonly<HeroPanelProps>) {
  const { t } = useTranslation("game_details");

  const { game, gameTitle, shopDetails } = useContext(gameDetailsContext);

  const getInfo = () => {
    if (!game) {
      const publisher = shopDetails?.publishers?.[0];

      return (
        <>
          <p>{gameTitle}</p>
          {publisher && <p>{t("publisher", { publisher })}</p>}
        </>
      );
    }

    return <HeroPanelPlaytime />;
  };

  return (
    <div className="hero-panel__container">
      <div className={cn("hero-panel", { "hero-panel--stuck": isStuck })}>
        <div className="hero-panel__content">{getInfo()}</div>
        <div className="hero-panel__actions">
          <HeroPanelActions />
        </div>
      </div>
    </div>
  );
}
