import type { ComponentType, SVGProps } from "react";
import { ChevronRightIcon, HeartIcon } from "@primer/octicons-react";
import Skeleton from "react-loading-skeleton";
import { useTranslation } from "react-i18next";
import type { InstantGamingStore } from "@types";

import BattleNetIcon from "@renderer/assets/icons/battle-net.svg?react";
import EaIcon from "@renderer/assets/icons/ea.svg?react";
import EpicIcon from "@renderer/assets/epic-integration-logo.svg?react";
import GogIcon from "@renderer/assets/icons/gog.svg?react";
import NintendoSwitchIcon from "@renderer/assets/icons/nintendo-switch.svg?react";
import PlayStationIcon from "@renderer/assets/PlayStation Logo Wordmark.svg?react";
import RockstarGamesIcon from "@renderer/assets/icons/rockstar-games.svg?react";
import SteamIcon from "@renderer/assets/bi-steam.svg?react";
import UbisoftIcon from "@renderer/assets/icons/ubisoft.svg?react";
import XboxIcon from "@renderer/assets/Xbox Logo.svg?react";
import instantGamingMark from "@renderer/assets/icons/instant-gaming.png";
import { useInstantGamingPrices } from "../use-instant-gaming-prices";
import { SidebarSection } from "../sidebar-section/sidebar-section";

import "./sidebar.scss";

const STORES: Record<
  InstantGamingStore,
  { name: string; Icon: ComponentType<SVGProps<SVGSVGElement>> }
> = {
  steam: { name: "Steam", Icon: SteamIcon },
  xbox: { name: "Xbox", Icon: XboxIcon },
  playstation: { name: "PlayStation", Icon: PlayStationIcon },
  nintendo: { name: "Nintendo Switch", Icon: NintendoSwitchIcon },
  epic: { name: "Epic Games", Icon: EpicIcon },
  gog: { name: "GOG", Icon: GogIcon },
  ubisoft: { name: "Ubisoft", Icon: UbisoftIcon },
  ea: { name: "EA", Icon: EaIcon },
  rockstar: { name: "Rockstar", Icon: RockstarGamesIcon },
  battlenet: { name: "Battle.net", Icon: BattleNetIcon },
};

export function InstantGamingSection() {
  const { t } = useTranslation("game_details");
  const { prices, formatter } = useInstantGamingPrices();

  if (prices === null) return null;

  return (
    <SidebarSection
      title="Instant Gaming"
      icon={
        <img
          className="instant-gaming__mark"
          src={instantGamingMark}
          alt=""
          width={16}
          height={16}
        />
      }
      badge={t("instant_gaming_sponsored")}
    >
      <div className="instant-gaming" aria-busy={!prices}>
        {/* No `data-track` here: the API counts these clicks. */}
        <ul className="instant-gaming__offers">
          {prices && formatter ? (
            prices.offers.map((offer) => {
              const { name, Icon } = STORES[offer.store];
              const saving = formatter.saving(offer);

              return (
                <li key={offer.id}>
                  <a
                    className="instant-gaming__offer"
                    href={offer.url}
                    target="_blank"
                    rel="noopener noreferrer sponsored"
                  >
                    <span className="instant-gaming__store-icon">
                      <Icon aria-hidden="true" focusable="false" />
                    </span>
                    <span className="instant-gaming__info">
                      <span>{t("instant_gaming_key", { store: name })}</span>
                      {offer.edition && (
                        <span className="instant-gaming__edition">
                          {offer.edition}
                        </span>
                      )}
                      {saving && (
                        <span className="instant-gaming__saving">
                          {t("instant_gaming_save", { amount: saving })}
                        </span>
                      )}
                    </span>
                    <span className="instant-gaming__prices">
                      <span className="instant-gaming__price">
                        {formatter.format(offer.price)}
                      </span>
                      {saving && offer.listPrice !== null && (
                        <s className="instant-gaming__list-price">
                          {formatter.format(offer.listPrice)}
                        </s>
                      )}
                    </span>
                    <ChevronRightIcon size={16} />
                  </a>
                </li>
              );
            })
          ) : (
            <>
              <OfferSkeleton />
              <OfferSkeleton />
            </>
          )}
        </ul>

        <p className="instant-gaming__note">
          <HeartIcon size={14} />
          <span>
            {t("instant_gaming_partner")}
            <br />
            {t("instant_gaming_support")}
          </span>
        </p>
      </div>
    </SidebarSection>
  );
}

function OfferSkeleton() {
  return (
    <li className="instant-gaming__offer instant-gaming__offer--skeleton">
      <Skeleton width={40} height={40} />
      <span className="instant-gaming__info">
        <Skeleton width={96} height={14} />
      </span>
      <span className="instant-gaming__prices">
        <Skeleton width={64} height={14} />
        <Skeleton width={88} height={12} />
      </span>
    </li>
  );
}
