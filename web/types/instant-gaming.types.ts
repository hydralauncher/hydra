export type InstantGamingStore =
  | "steam"
  | "xbox"
  | "playstation"
  | "nintendo"
  | "epic"
  | "gog"
  | "ubisoft"
  | "ea"
  | "rockstar"
  | "battlenet";

export interface InstantGamingOffer {
  id: number;
  store: InstantGamingStore;
  /** In major units of the response's currency. */
  price: number;
  /** Null when there is no discount to show. */
  listPrice: number | null;
  /** The key's own name when it is for another edition than the page's. */
  edition: string | null;
  url: string;
}

export interface InstantGamingPrices {
  currency: string;
  offers: InstantGamingOffer[];
}
