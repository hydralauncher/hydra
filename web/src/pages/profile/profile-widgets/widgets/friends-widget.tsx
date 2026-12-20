import { useContext } from "react";
import { useTranslation } from "react-i18next";
import { userProfileContext } from "@renderer/context";
import { useFormat } from "@renderer/hooks";
import { useFriendsSummary } from "./use-friends-summary";
import { WidgetEmpty } from "./widget-empty";

const MAX_AVATARS = 5;

export function FriendsWidget() {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const { userProfile } = useContext(userProfileContext);
  const friends = userProfile?.friends ?? [];
  const summary = useFriendsSummary();
  const total = summary?.total ?? userProfile?.totalFriends ?? null;
  const label = t("widget_friends_name");

  if ((total ?? 0) === 0 && friends.length === 0) {
    return <WidgetEmpty label={label} text={t("widget_friends_empty")} />;
  }

  return (
    <div className="w__in">
      <span className="lbl">{label}</span>
      <span className="sp" />
      <div className="avs">
        {friends.slice(0, MAX_AVATARS).map((friend) =>
          friend.profileImageUrl ? (
            <img
              key={friend.id}
              src={friend.profileImageUrl}
              alt={friend.displayName}
              title={friend.displayName}
              draggable={false}
            />
          ) : (
            <span
              key={friend.id}
              className="avs__none"
              title={friend.displayName}
            >
              {friend.displayName.slice(0, 1).toUpperCase()}
            </span>
          )
        )}
      </div>
      {total !== null && (
        <span className="mid friends__n">{formatNumber(total)}</span>
      )}
      {summary && (
        <span className="meta">
          <span className="dot friends__dot" />
          {t("widget_friends_online", { count: summary.online })}
        </span>
      )}
    </div>
  );
}
