import { Focusable } from "@decky/ui";
import type { ReactNode } from "react";
import type { Cloud, Game } from "../backend";
import { cloudLine, coverUrl, formatDay, formatPlaytime, headerUrls, titleOf } from "../format";
import { ATTENTION, Art, Icon, MUTED, type IconName } from "./ui";

export { ATTENTION } from "./ui";

/** The icon of a save's state, in a list and on a card. */
export function cloudIcon(cloud: Cloud | null | undefined): IconName | null {
  if (!cloud?.available) return null;
  switch (cloud.state) {
    case "synced":
      return "check";
    case "remote-ahead":
      return "down";
    case "conflict":
    case "partial":
      return "warn";
    case "local-ahead":
      return "up";
    default:
      return "cloud";
  }
}

/** A game's wide art, or its cover on the same tile when that is all it has. */
export function GameCapsule({ game }: { game: Game }) {
  const box = { width: 75, height: 35, borderRadius: 2 };
  return <Art urls={game.shop === "custom" ? [coverUrl(game)] : headerUrls(game)} style={box} />;
}

/** A game of a list: art, name, then a line under it and the state of its save. */
export function GameRow({
  game,
  onOpen,
  attention: asks,
}: {
  game: Game;
  onOpen: () => void;
  /** What the player must do, instead of the save's state. */
  attention?: string | null;
}) {
  const line = cloudLine(game.cloud);
  const label = asks ?? (line?.attention ? line.detail || line.label : null);
  const description: ReactNode = label ? (
    <span style={{ color: ATTENTION }}>{label}</span>
  ) : (
    `${formatDay(game.lastTimePlayed)} · ${formatPlaytime(game.playTimeInMilliseconds)}`
  );
  const icon = asks ? "warn" : cloudIcon(game.cloud);
  return (
    <Focusable className="hydra-row" focusClassName="hydra-focus" noFocusRing onActivate={onOpen} onClick={onOpen}>
      <GameCapsule game={game} />
      <div style={{ flex: 1, minWidth: 0 }}>
        <div className="hydra-ell" style={{ fontSize: 15, lineHeight: "20px", color: "#fff" }}>
          {titleOf(game)}
        </div>
        <div className="hydra-ell" style={{ fontSize: 12, lineHeight: "16px", color: MUTED }}>
          {description}
        </div>
      </div>
      {icon && icon !== "cloud" && <Icon name={icon} color={label ? ATTENTION : MUTED} />}
    </Focusable>
  );
}
