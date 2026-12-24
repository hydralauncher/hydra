import type { CSSProperties, RefObject } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { PixelIcon, rampColor } from "@renderer/components/gamification";
import type { TrailKey } from "@types";
import { TRAIL_ICONS } from "../mission-catalog";
import type { Celebration, TrailLevelView } from "./trail-view-model";

export const ORBIT_SIZE = 300;
const ORBIT_CENTER = ORBIT_SIZE / 2;
const FIRST_RADIUS = 38;
const LAST_RADIUS = 140;
const LOCKED_DOT_ANGLE = -0.7;
const LOCKED_RING_COLOR = "rgba(255, 255, 255, 0.14)";
const LOCKED_RING_WIDTH = 1.5;
const LOCKED_RING_DASHES = "2 6";
const CURRENT_RING_WIDTH = 4;
const REACHED_RING_WIDTH = 2;
const REACHED_RING_OPACITY = 0.6;

export const getRingRadius = (index: number, total: number) =>
  FIRST_RADIUS +
  (index * (LAST_RADIUS - FIRST_RADIUS)) / Math.max(1, total - 1);

export const getRingColor = (index: number, total: number) =>
  rampColor(index / Math.max(1, total - 1));

const getSweep = ({ state, fraction }: TrailLevelView) => {
  if (state === "current") return fraction * 2 * Math.PI;
  return state === "locked" ? LOCKED_DOT_ANGLE : 0;
};

const toPercent = (value: number) => `${(value / ORBIT_SIZE) * 100}%`;

const getRingStyle = (
  { state, fraction }: TrailLevelView,
  color: string,
  circumference: number
): CSSProperties => {
  if (state === "locked") {
    return {
      stroke: LOCKED_RING_COLOR,
      strokeWidth: LOCKED_RING_WIDTH,
      strokeDasharray: LOCKED_RING_DASHES,
    };
  }
  if (state === "current") {
    return {
      stroke: color,
      strokeWidth: CURRENT_RING_WIDTH,
      strokeLinecap: "round",
      strokeDasharray: `${fraction * circumference} ${circumference}`,
    };
  }
  return {
    stroke: color,
    strokeOpacity: REACHED_RING_OPACITY,
    strokeWidth: REACHED_RING_WIDTH,
    strokeDasharray: `${circumference} ${circumference}`,
  };
};

interface TrailOrbitsProps {
  trailKey: TrailKey;
  views: TrailLevelView[];
  selectedLevel: number;
  celebration: Celebration | null;
  bannerText: string;
  orbitsRef: RefObject<HTMLDivElement | null>;
  onSelect: (level: number) => void;
}

export function TrailOrbits({
  trailKey,
  views,
  selectedLevel,
  celebration,
  bannerText,
  orbitsRef,
  onSelect,
}: Readonly<TrailOrbitsProps>) {
  const { t } = useTranslation("user_profile");
  const total = views.length;
  const isFilling = celebration?.phase === "fill";
  const isDone = celebration?.phase === "done";

  return (
    <div className="missions-orbits" ref={orbitsRef}>
      <svg viewBox={`0 0 ${ORBIT_SIZE} ${ORBIT_SIZE}`} aria-hidden="true">
        {views.map((view, index) => {
          const radius = getRingRadius(index, total);
          const circumference = 2 * Math.PI * radius;
          const color = getRingColor(index, total);
          const isCelebrated = celebration?.level === view.level.level;
          const isNext = isDone && celebration.level + 1 === view.level.level;
          const circle = {
            cx: ORBIT_CENTER,
            cy: ORBIT_CENTER,
            r: radius,
          };

          return (
            <g key={index}>
              <circle
                key={isCelebrated ? celebration.phase : "ring"}
                {...circle}
                className={cn("missions-orbits__ring", {
                  "missions-orbits__ring--filling": isCelebrated && isFilling,
                  "missions-orbits__ring--done": isCelebrated && isDone,
                  "missions-orbits__ring--next": isNext,
                })}
                style={
                  {
                    ...getRingStyle(view, color, circumference),
                    "--ring-from": view.fraction * circumference,
                    "--ring-length": circumference,
                  } as CSSProperties
                }
              />
              {isCelebrated && isDone && (
                <>
                  <circle
                    {...circle}
                    className="missions-orbits__wave"
                    stroke={color}
                  />
                  <circle
                    {...circle}
                    className="missions-orbits__wave missions-orbits__wave--second"
                    stroke={color}
                  />
                </>
              )}
            </g>
          );
        })}
      </svg>

      <div aria-hidden="true">
        {views.map((view, index) => {
          const level = view.level.level;
          const radius = getRingRadius(index, total);
          const angle = getSweep(view) - Math.PI / 2;
          const isCelebrated = celebration?.level === level;

          return (
            <button
              data-track="mission_trail"
              key={`${trailKey}-${level}`}
              type="button"
              tabIndex={-1}
              className={cn(
                "missions-orbits__dot",
                `missions-orbits__dot--${view.state}`,
                {
                  "missions-orbits__dot--selected": level === selectedLevel,
                  "missions-orbits__dot--racing": isCelebrated && isFilling,
                  "missions-orbits__dot--pop": isCelebrated && isDone,
                }
              )}
              style={{
                left: toPercent(ORBIT_CENTER + radius * Math.cos(angle)),
                top: toPercent(ORBIT_CENTER + radius * Math.sin(angle)),
              }}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => onSelect(level)}
            >
              <span />
            </button>
          );
        })}
      </div>

      <span
        className={cn("missions-orbits__core", {
          "missions-orbits__core--bump": isDone,
        })}
      >
        <PixelIcon name={TRAIL_ICONS[trailKey]} size={24} />
      </span>

      {isDone && (
        <div className="missions-orbits__banner">
          <small>{t("trail_level_reached_banner")}</small>
          <strong>{bannerText}</strong>
        </div>
      )}
    </div>
  );
}
