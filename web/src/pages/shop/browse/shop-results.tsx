import { useTranslation } from "react-i18next";
import { SearchIcon } from "@primer/octicons-react";
import { Button } from "@renderer/components";
import { TabEmpty } from "@renderer/pages/profile/profile-content/showcase/tab-empty";
import {
  SHOP_KINDS,
  type ShopItem,
  type ShopKind,
} from "../catalogue/shop-model";
import { ShopCard } from "../item/shop-card";
import "./shop-results.scss";

interface ShopResultsProps {
  items: readonly ShopItem[];
  isEverythingOwned: boolean;
  onClear: () => void;
  onShowOwned: () => void;
}

export function ShopResults({
  items,
  isEverythingOwned,
  onClear,
  onShowOwned,
}: Readonly<ShopResultsProps>) {
  const { t } = useTranslation("shop");

  if (items.length === 0) {
    return isEverythingOwned ? (
      <TabEmpty icon={SearchIcon} title={t("all_owned")}>
        <Button theme="outline" onClick={onShowOwned}>
          {t("show_owned")}
        </Button>
      </TabEmpty>
    ) : (
      <TabEmpty icon={SearchIcon} title={t("nothing_matches")}>
        <Button theme="outline" onClick={onClear}>
          {t("clear_filters")}
        </Button>
      </TabEmpty>
    );
  }

  const titles: Record<ShopKind, string> = {
    "game-widget": t("tab_game_widgets"),
    frame: t("tab_frames"),
    "hydra-widget": t("tab_hydra_widgets"),
  };
  const groups = SHOP_KINDS.map((kind) => ({
    kind,
    items: items.filter((item) => item.kind === kind),
  })).filter((group) => group.items.length > 0);

  return (
    <div className="shop-results">
      {groups.map((group) => (
        <section key={group.kind}>
          {groups.length > 1 && <h3>{titles[group.kind]}</h3>}
          <div className="shop-results__grid">
            {group.items.map((item) => (
              <ShopCard key={item.id} item={item} />
            ))}
          </div>
        </section>
      ))}
    </div>
  );
}
