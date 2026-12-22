import type {
  GameShop,
  GameStats,
  CatalogueGameIdentity,
  LibraryGame,
  LibraryGamePresentation,
  ShopDetailsWithAssets,
  UserAchievement,
} from "@types";

export type GameOptionsCategoryId =
  | "general"
  | "locations"
  | "assets"
  | "hydra_cloud"
  | "epic_cloud"
  | "hydra_cloud_legacy"
  | "compatibility"
  | "danger_zone";

export interface GameDetailsContext {
  game: LibraryGame | null;
  presentation: LibraryGamePresentation | null;
  catalogueGame: CatalogueGameIdentity;
  shopDetails: ShopDetailsWithAssets | null;
  shop: GameShop;
  gameTitle: string;
  isLoading: boolean;
  objectId: string | undefined;
  showGameOptionsModal: boolean;
  gameOptionsInitialCategory: GameOptionsCategoryId;
  stats: GameStats | null;
  achievements: UserAchievement[] | null;
  hasNSFWContentBlocked: boolean;
  isTransferring: boolean;
  transferProgress: number;
  selectGameExecutable: () => Promise<string | null>;
  updateGame: () => Promise<void>;
  refreshGameDetails: () => Promise<void>;
  setShowGameOptionsModal: React.Dispatch<React.SetStateAction<boolean>>;
  setGameOptionsInitialCategory: React.Dispatch<
    React.SetStateAction<GameOptionsCategoryId>
  >;
  setHasNSFWContentBlocked: React.Dispatch<React.SetStateAction<boolean>>;
  cancelTransfer: () => void;
}
