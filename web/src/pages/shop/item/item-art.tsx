import { FramedAvatar } from "@renderer/components/gamification";
import { WidgetMini } from "@renderer/pages/profile/profile-widgets/registry/widget-mini";
import "@renderer/pages/profile/profile-widgets/edit/widgets-panel.scss";
import type { ShopItem } from "../catalogue/shop-model";
import { useShop } from "../shop-context";

interface ItemArtProps {
  item: ShopItem;
  avatarSize: number;
}

export function ItemArt({ item, avatarSize }: Readonly<ItemArtProps>) {
  const { profile } = useShop();

  return item.kind === "frame" ? (
    <FramedAvatar
      size={avatarSize}
      frame={item.frame}
      src={profile.profileImageUrl}
      alt=""
    />
  ) : (
    <WidgetMini type={item.widget} />
  );
}
