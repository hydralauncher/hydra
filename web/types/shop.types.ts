export type FrameAssetType = "IMAGE" | "VIDEO";

export interface AvatarFrame {
  key: string;
  assetUrl: string;
  assetType: FrameAssetType;
}

export interface ShopFrame extends AvatarFrame {
  name: string;
  price: number;
  releasedAt: string;
  isOwned: boolean;
  isEquipped: boolean;
}

export interface ShopFrameCollection {
  slug: string;
  title: string;
  iconUrl: string | null;
  iconName: string | null;
  author: { name: string; url: string | null };
  releasedAt: string | null;
  updatedAt: string;
  frames: ShopFrame[];
}

export interface ShopFramesResponse {
  collections: ShopFrameCollection[];
}

export interface FramePurchaseResponse {
  wasPurchased: boolean;
  key: string;
  coins: number;
}

export interface EquipFrameResponse {
  equippedFrameKey: string | null;
}
