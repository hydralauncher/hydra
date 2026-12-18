import { useContext, useMemo } from "react";
import { userProfileContext } from "@renderer/context";
import type { WidgetSettings } from "../layout/layout-document";
import { readBadgesSettings, splitBadges } from "./badges-settings-model";

export function useEarnedBadges(settings: WidgetSettings) {
  const { userProfile, badges } = useContext(userProfileContext);
  return useMemo(
    () =>
      splitBadges(
        (userProfile?.badges ?? []).flatMap((name) => {
          const badge = badges.find((item) => item.name === name);
          return badge ? [badge] : [];
        }),
        readBadgesSettings(settings)
      ),
    [badges, userProfile?.badges, settings]
  );
}
