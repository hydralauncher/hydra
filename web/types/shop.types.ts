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

export type ShopHighlightStyle =
  "stack" | "dots" | "grid" | "arc" | "columns" | "showcase";

export type ShopHighlightAction =
  | {
      type: "tab";
      target: "all" | "game-widget" | "frame" | "hydra-widget";
    }
  | { type: "game" | "item"; target: string }
  | { type: "cart"; target: null };

export interface ShopHighlight {
  id: number;
  style: ShopHighlightStyle;
  kicker: string;
  title: string;
  text: string;
  buttonLabel: string;
  iconUrl: string | null;
  background: { url: string; type: FrameAssetType } | null;
  action: ShopHighlightAction;
  showPrice: boolean;
  sources: { type: "frames" | "widgets"; key: string }[];
  hiddenItems: string[];
}

export interface ShopHighlightsResponse {
  highlights: ShopHighlight[];
}

export interface ShopWidgetsResponse {
  widgets: { type: string; sortOrder: number; price: number | null }[];
}
