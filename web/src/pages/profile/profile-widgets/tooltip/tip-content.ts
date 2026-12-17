import type { UserGame } from "@types";

export interface AchTipInfo {
  game: string | null;
  gameIcon: string | null;
  tier: number;
  percent: string | null;
  highlight: string;
}

export interface ActivityTipGame {
  title: string;
  icon: string | null;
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
  | { kind: "plat"; userId: string; game: UserGame }
  | { kind: "shelf"; userId: string; games: UserGame[] }
  | {
      kind: "activity";
      date: Date;
      seconds: number;
      games: ActivityTipGame[];
    };
