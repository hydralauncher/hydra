import { useContext, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type {
  InstantGamingOffer,
  InstantGamingPrices,
  InstantGamingStore,
} from "@types";

import { gameDetailsContext } from "@renderer/context";
import { useAppSelector, useInstantGamingFeature } from "@renderer/hooks";
import { bridge } from "@renderer/platform";
import { env } from "@renderer/platform/env";

const STORES = new Set<InstantGamingStore>([
  "steam",
  "xbox",
  "playstation",
  "nintendo",
  "epic",
  "gog",
  "ubisoft",
  "ea",
  "rockstar",
  "battlenet",
]);

const originOf = (url: string) =>
  URL.canParse(url) ? new URL(url).origin : null;

// The links go through the Hydra API, which counts the click and redirects.
const LINK_ORIGINS = new Set(
  [
    "https://api.hydralauncher.gg",
    originOf(env.apiUrl),
    originOf(env.devApiTarget),
  ].filter((origin) => origin !== null)
);

const isShowable = (offer: InstantGamingOffer) =>
  STORES.has(offer.store) &&
  Number.isFinite(offer.price) &&
  LINK_ORIGINS.has(originOf(offer.url) ?? "");

const createPriceFormatter = (language: string, currency: string) => {
  const formatter = new Intl.NumberFormat(language, {
    style: "currency",
    currency,
  });
  const minorUnits =
    10 ** (formatter.resolvedOptions().maximumFractionDigits ?? 2);

  return {
    format: (value: number) => formatter.format(value),
    // Whole minor units, so 99.99 - 80.54 has no float error.
    saving: ({ price, listPrice }: InstantGamingOffer) => {
      if (listPrice === null) return null;
      const saved =
        Math.round(listPrice * minorUnits) - Math.round(price * minorUnits);
      return saved > 0 ? formatter.format(saved / minorUnits) : null;
    },
  };
};

/** Null until the stored preferences are known. */
const usePricesPreference = () => {
  const preferences = useAppSelector((state) => state.userPreferences.value);
  const [stored, setStored] = useState<boolean | null>(null);
  const isPending = preferences === null;

  // The store's null means "still loading" or "nothing saved yet". Reading
  // the saved value tells them apart, so the box never asks for prices the
  // user turned off.
  useEffect(() => {
    if (!isPending) return;
    let isCurrent = true;

    void bridge
      .getUserPreferences()
      .then((saved) => saved?.showInstantGamingPrices ?? true)
      // The user may have turned the prices off.
      .catch(() => false)
      .then((value) => {
        if (isCurrent) setStored(value);
      });

    return () => {
      isCurrent = false;
    };
  }, [isPending]);

  return preferences ? (preferences.showInstantGamingPrices ?? true) : stored;
};

const SHARED_FOR_MS = 10 * 60 * 1000;

let shared: {
  key: string;
  at: number;
  request: Promise<InstantGamingPrices | null>;
} | null = null;

/** Going back to a game doesn't ask again. */
const requestPrices = (objectId: string, language: string) => {
  const key = `${objectId}:${language}`;
  if (shared?.key === key && Date.now() - shared.at < SHARED_FOR_MS) {
    return shared.request;
  }

  // `needsAuth: false` only skips the signed-in check: the session cookie
  // still goes with the request.
  const request = bridge.hydraApi
    .get<InstantGamingPrices>(`/games/steam/${objectId}/prices`, {
      params: { language },
      needsAuth: false,
    })
    .then((response) => {
      const offers = response.offers.filter(isShowable);
      // Throws on a currency code the browser can't format.
      createPriceFormatter(language, response.currency);
      return offers.length > 0 ? { ...response, offers } : null;
    })
    .catch(() => {
      if (shared?.request === request) shared = null;
      return null;
    });

  shared = { key, at: Date.now(), request };
  return request;
};

/** Prices are undefined while loading, null when there is nothing to show. */
export const useInstantGamingPrices = () => {
  const { i18n } = useTranslation();
  const { catalogueGame } = useContext(gameDetailsContext);
  const { isEnabled } = useInstantGamingFeature();
  const isPreferenceOn = usePricesPreference();
  const { shop, objectId } = catalogueGame;
  // The locale Hydra has for it: "en" for a browser in "en-US".
  const apiLanguage = i18n.resolvedLanguage ?? i18n.language;
  const key =
    isEnabled && isPreferenceOn && shop === "steam" && objectId
      ? `${objectId}:${apiLanguage}`
      : null;

  const [answer, setAnswer] = useState<{
    key: string;
    prices: InstantGamingPrices | null;
  } | null>(null);

  useEffect(() => {
    if (!key || !objectId) return;
    let isCurrent = true;

    void requestPrices(objectId, apiLanguage).then((prices) => {
      if (isCurrent) setAnswer({ key, prices });
    });

    return () => {
      isCurrent = false;
    };
  }, [key, objectId, apiLanguage]);

  // An answer for another game or language never shows here.
  const loaded = answer?.key === key ? answer?.prices : undefined;
  const prices = key ? loaded : null;
  const currency = prices?.currency;
  const formatter = useMemo(
    () => (currency ? createPriceFormatter(i18n.language, currency) : null),
    [i18n.language, currency]
  );

  return { prices, formatter };
};
