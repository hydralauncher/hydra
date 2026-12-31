import { FramedAvatar } from "@renderer/components/gamification";
import { WidgetMini } from "@renderer/pages/profile/profile-widgets/registry/widget-mini";
import "@renderer/pages/profile/profile-widgets/edit/widgets-panel.scss";
import type { ShopItem } from "../catalogue/shop-model";
import { useShop } from "../shop-context";

const AVATAR_SHARE = 0.62;

interface SceneArtProps {
  item: ShopItem;
  side: number;
}

export function SceneArt({ item, side }: Readonly<SceneArtProps>) {
  const { profile } = useShop();

  return item.kind === "frame" ? (
    <span className="shop-scene__frame">
      <FramedAvatar
        size={Math.round(side * AVATAR_SHARE)}
        frame={item.frame}
        src={profile.profileImageUrl}
        alt=""
      />
    </span>
  ) : (
    <WidgetMini type={item.widget} />
  );
}
