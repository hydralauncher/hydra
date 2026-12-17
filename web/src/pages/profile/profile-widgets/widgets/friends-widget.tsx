import { useContext } from "react";
import { useTranslation } from "react-i18next";
import { PeopleIcon } from "@primer/octicons-react";
import { userProfileContext } from "@renderer/context";
import { useFormat } from "@renderer/hooks";
import { Avatar } from "@renderer/components";
import { WidgetEmpty } from "./widget-empty";

const MAX_AVATARS = 4;

export function FriendsWidget() {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const { userProfile } = useContext(userProfileContext);
  const friends = userProfile?.friends ?? [];
  const total = userProfile?.totalFriends ?? friends.length;

  if (total === 0 && friends.length === 0) {
    return (
      <WidgetEmpty
        icon={<PeopleIcon size={20} />}
        text={t("widget_friends_empty")}
      />
    );
  }

  return (
    <div className="friends-widget">
      <span className="friends-widget__label widget-label">
        {t("widget_friends_name")}
      </span>
      <strong className="friends-widget__value">{formatNumber(total)}</strong>
      <div className="friends-widget__avatars">
        {friends.slice(0, MAX_AVATARS).map((friend) => (
          <Avatar
            key={friend.id}
            size={26}
            src={friend.profileImageUrl}
            alt={friend.displayName}
          />
        ))}
      </div>
    </div>
  );
}
