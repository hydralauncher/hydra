import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import type { WidgetFriend } from "./friends-api";

export function useFriendText() {
  const { t } = useTranslation("user_profile");

  return useCallback(
    (friend: Pick<WidgetFriend, "currentGame" | "isOnline">) => {
      const game = friend.currentGame
        ? t("widget_friends_playing", { game: friend.currentGame.title })
        : null;
      let status: string | null = null;
      if (friend.isOnline !== undefined) {
        status = friend.isOnline
          ? t("widget_friends_status_online")
          : t("widget_friends_status_offline");
      }
      return { game, status };
    },
    [t]
  );
}
