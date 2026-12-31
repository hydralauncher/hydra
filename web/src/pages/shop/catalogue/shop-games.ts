import type { StatsGame } from "@renderer/pages/profile/profile-widgets/registry/widget-registry";

const STEAM_IDS: Readonly<Record<string, string>> = {
  balatro: "2379780",
  "black-myth-wukong": "2358720",
  cuphead: "268910",
  "dave-the-diver": "1868140",
  fnaf: "319510",
  hades: "1145360",
  hades2: "1145350",
  "hollow-knight": "367520",
  mewgenics: "686060",
  "nine-sols": "1809540",
  re4: "254700",
  "red-dead-redemption-2": "1174180",
  "resident-evil-7": "418370",
} satisfies Record<StatsGame, string> & Record<string, string>;

export interface ShopGame {
  slug: string;
  name: string;
  iconUrl: string | null;
  statsGame: StatsGame | null;
  isMine: boolean;
  hasSave: boolean;
  widgetCount: number;
  frameCount: number;
  frameAuthor: string | null;
}

export const steamIdOf = (slug: string): string | null =>
  STEAM_IDS[slug] ?? null;
