import type { UserGame } from "@types";
import type { PlayActivityGame } from "../../../leaderboards/global-leaderboard";
import type { WidgetFriend } from "../widgets/friends-api";

export interface AchTipInfo {
  game: string | null;
  gameIcon: string | null;
  tier: number;
  percent: string | null;
  highlight: string;
}

export type TipContent =
  | { kind: "text"; text: string }
  | ({ kind: "game" } & AchTipInfo)
  | ({ kind: "ach"; title: string; description: string } & AchTipInfo)
  | {
      kind: "badge";
      icon: string;
      name: string;
      earnedAt: string | null;
      description: string;
    }
  | { kind: "friend"; friend: WidgetFriend }
  | {
      kind: "friends";
      userId: string;
      isMe: boolean;
      count: number;
      shownIds: string[];
    }
  | { kind: "plat"; userId: string; game: UserGame }
  | { kind: "shelf"; userId: string; games: UserGame[] }
  | {
      kind: "activity";
      date: Date;
      seconds: number;
      games: PlayActivityGame[];
    };
