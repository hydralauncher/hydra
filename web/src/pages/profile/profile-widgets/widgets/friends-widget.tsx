import { useContext } from "react";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { useFormat } from "@renderer/hooks";
import { useFriendsSummary } from "./use-friends-summary";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";
import "./widget-text.scss";
import "./friends-widget.scss";

const MAX_AVATARS = 5;

export function FriendsWidget({ widgetId, settings }: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const { userProfile } = useContext(userProfileContext);
  const summary = useFriendsSummary(widgetId, settings);
  const friends = [...(userProfile?.friends ?? [])].sort(
    (a, b) => Number(Boolean(b.isOnline)) - Number(Boolean(a.isOnline))
  );
  const total = summary?.total ?? userProfile?.totalFriends ?? 0;
  const label = t("widget_friends_name");

  if (total === 0 && friends.length === 0) {
    return <WidgetEmpty label={label} text={t("widget_friends_empty")} />;
  }

  return (
    <div className="friends">
      <span className="widget-text__label">{label}</span>
      <div className="friends__faces">
        {friends.slice(0, MAX_AVATARS).map((friend) =>
          friend.profileImageUrl ? (
            <img
              key={friend.id}
              src={friend.profileImageUrl}
              alt={friend.displayName}
              draggable={false}
            />
          ) : (
            <span key={friend.id} aria-label={friend.displayName}>
              {friend.displayName.slice(0, 1).toUpperCase()}
            </span>
          )
        )}
      </div>
      <span className="friends__total">{formatNumber(total)}</span>
      {summary && (
        <span className="widget-text__meta">
          <i className="friends__dot" />
          {t("widget_friends_online", { count: summary.online })}
        </span>
      )}
    </div>
  );
}
