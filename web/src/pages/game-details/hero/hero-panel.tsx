import { useContext } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";

import { useDate } from "@renderer/hooks";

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

  const { formatDate } = useDate();

  const { game, repacks } = useContext(gameDetailsContext);

  const getInfo = () => {
    if (!game) {
      const [latestRepack] = repacks;

      if (latestRepack) {
        const lastUpdate = latestRepack.uploadDate
          ? formatDate(latestRepack.uploadDate!)
          : "";
        const repacksCount = repacks.length;

        return (
          <>
            <p>{t("updated_at", { updated_at: lastUpdate })}</p>
            <p>{t("download_options", { count: repacksCount })}</p>
          </>
        );
      }

      return <p>{t("no_downloads")}</p>;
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
