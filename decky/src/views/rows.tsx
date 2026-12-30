import { Field } from "@decky/ui";
import type { ReactNode } from "react";
import type { Cloud, Game } from "../backend";
import { cloudLine, formatDay, formatMoment, formatPlaytime, iconUrl, titleOf } from "../format";

/** The colour of a line that asks something of the player. */
export const ATTENTION = "#ffc56e";

function CloudIcon({ attention }: { attention: boolean }) {
  if (attention) {
    return (
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke={ATTENTION} strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
        <path d="M12 3.5l9.5 16.5h-19z" />
        <path d="M12 10v4.5" />
        <circle cx="12" cy="17.2" r="0.9" fill={ATTENTION} />
      </svg>
    );
  }
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <path d="M7 18.5a4.5 4.5 0 0 1-.6-8.96 6 6 0 0 1 11.5 1.5A3.8 3.8 0 0 1 17.5 18.5z" />
    </svg>
  );
}

/** The small status line under a running game. */
export function CloudStatus({ cloud }: { cloud: Cloud | null | undefined }) {
  const line = cloudLine(cloud);
  if (!line) return null;
  // The detail goes on after the label: a date keeps its capitals ("Dec 16", "PM").
  const detail =
    cloud?.state === "synced"
      ? formatMoment(cloud.remoteUpdatedAt)
      : line.detail.charAt(0).toLowerCase() + line.detail.slice(1);
  return (
    <div
      style={{
        display: "flex",
        alignItems: "center",
        gap: 8,
        fontSize: 12,
        lineHeight: "16px",
        color: line.attention ? ATTENTION : "#b8bcbf",
      }}
    >
      <CloudIcon attention={line.attention} />
      <span>{detail && !line.attention ? `${line.label}, ${detail}` : line.label}</span>
    </div>
  );
}

/** A game's art, or an empty tile of the same size when it has none. */
export function GameArt({ game, size }: { game: Game; size: number }) {
  const url = iconUrl(game);
  const box = { width: size, height: size, borderRadius: 2, flexShrink: 0 };
  return url ? (
    <img src={url} alt="" style={{ ...box, objectFit: "cover" }} />
  ) : (
    <div style={{ ...box, background: "rgba(255, 255, 255, 0.06)" }} />
  );
}

/** A game of the recent list: art, name, then day and hours (a long name keeps its width). */
export function GameRow({
  game,
  onOpen,
  last,
  attention: asks,
}: {
  game: Game;
  onOpen: () => void;
  last: boolean;
  /** What the player must do, instead of the save's state. */
  attention?: string | null;
}) {
  const line = cloudLine(game.cloud);
  const label = asks ?? (line?.attention ? line.label : null);
  const description: ReactNode = label ? (
    <span style={{ color: ATTENTION }}>{label}</span>
  ) : (
    `${formatDay(game.lastTimePlayed)} · ${formatPlaytime(game.playTimeInMilliseconds)}`
  );
  return (
    <Field
      label={
        <div style={{ display: "flex", alignItems: "center", gap: 12, minWidth: 0 }}>
          <GameArt game={game} size={40} />
          <div style={{ minWidth: 0 }}>
            <div style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
              {titleOf(game)}
            </div>
            <div style={{ fontSize: 12, lineHeight: "16px", color: "#b8bcbf" }}>{description}</div>
          </div>
        </div>
      }
      bottomSeparator={last ? "none" : "standard"}
      focusable
      highlightOnFocus
      onActivate={onOpen}
      onClick={onOpen}
    />
  );
}
