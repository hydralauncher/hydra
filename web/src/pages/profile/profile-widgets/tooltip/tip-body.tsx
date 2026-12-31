import { useTranslation } from "react-i18next";
import { ACH_TIER_KEYS } from "../widgets/ach-settings-model";
import { needsInk } from "../widgets/level-gradient";
import { PlatTip, ShelfTip } from "./plat-tip";
import { ActivityTip } from "./activity-tip";
import { FriendTip } from "./friend-tip";
import { FriendsTip } from "./friends-tip";
import type { AchTipInfo, TipContent } from "./tip-content";

function TierRow({ tier, percent, highlight }: Readonly<AchTipInfo>) {
  const { t } = useTranslation("user_profile");
  return (
    <div className="cursor-tip__tier">
      <i
        className={`cursor-tip__chip cursor-tip__chip--${tier}`}
        style={
          tier === 4
            ? { color: needsInk(highlight) ? "#0d0d0d" : "#ffffff" }
            : undefined
        }
      >
        {t(ACH_TIER_KEYS[tier])}
      </i>
      {percent && <span>{percent}</span>}
    </div>
  );
}

function GameRow({
  game,
  gameIcon,
  small,
}: Readonly<{
  game: string | null;
  gameIcon: string | null;
  small?: boolean;
}>) {
  if (!game) return null;
  return (
    <div
      className={
        small ? "cursor-tip__game cursor-tip__game--small" : "cursor-tip__game"
      }
    >
      {gameIcon && <img src={gameIcon} alt="" />}
      <b>{game}</b>
    </div>
  );
}

export function TipBody({ content }: Readonly<{ content: TipContent }>) {
  const { t } = useTranslation("user_profile");

  switch (content.kind) {
    case "text":
      return <p className="cursor-tip__text">{content.text}</p>;
    case "game":
      return (
        <>
          <GameRow game={content.game} gameIcon={content.gameIcon} />
          <TierRow {...content} />
        </>
      );
    case "ach":
      return (
        <>
          <b className="cursor-tip__title">{content.title}</b>
          {content.description && (
            <p className="cursor-tip__text">{content.description}</p>
          )}
          <GameRow game={content.game} gameIcon={content.gameIcon} small />
          <TierRow {...content} />
        </>
      );
    case "badge":
      return (
        <>
          <div className="cursor-tip__badge">
            <img src={content.icon} alt="" />
            <div>
              <b>{content.name}</b>
              {content.earnedAt && (
                <span>
                  {t("widget_tip_earned", { date: content.earnedAt })}
                </span>
              )}
            </div>
          </div>
          {content.description && (
            <p className="cursor-tip__text">{content.description}</p>
          )}
        </>
      );
    case "friend":
      return <FriendTip friend={content.friend} />;
    case "friends":
      return (
        <FriendsTip
          userId={content.userId}
          isMe={content.isMe}
          count={content.count}
          shownIds={content.shownIds}
        />
      );
    case "plat":
      return <PlatTip userId={content.userId} game={content.game} />;
    case "shelf":
      return <ShelfTip userId={content.userId} games={content.games} />;
    case "activity":
      return (
        <ActivityTip
          date={content.date}
          seconds={content.seconds}
          games={content.games}
        />
      );
  }
}
