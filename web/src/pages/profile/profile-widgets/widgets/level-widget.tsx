import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { useProfileGamification } from "../../use-profile-gamification";
import { useFormat } from "@renderer/hooks";
import { useHighlight, useHighlightFlat } from "./highlight-context";
import { levelBar, mountLevelGradient, needsInk } from "./level-gradient";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";

export function useLevelHidden() {
  const { level } = useProfileGamification();
  return !level;
}

function LevelGradient({ color }: Readonly<{ color: string }>) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const colorRef = useRef(color);
  colorRef.current = color;
  const redrawRef = useRef<() => void>(() => {});

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const mounted = mountLevelGradient(canvas, () => colorRef.current);
    redrawRef.current = mounted.redraw;
    return mounted.dispose;
  }, []);

  useEffect(() => {
    redrawRef.current();
  }, [color]);

  return <canvas className="lw__gl" ref={canvasRef} aria-hidden />;
}

export function LevelWidget({ settings, isEditing }: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const { level: progress } = useProfileGamification();
  const color = useHighlight();
  const flat = useHighlightFlat();
  const label = t("widget_level_name");

  if (!progress) {
    return (
      <WidgetEmpty
        label={label}
        text={t(isEditing ? "widget_level_empty_owner" : "widget_level_empty")}
      />
    );
  }

  const isMax = progress.xpToNextLevel === null;
  const span = progress.xpToNextLevel ?? 0;
  const ratio = isMax ? 1 : Math.min(1, progress.xp / Math.max(1, span));
  const percent = Math.round(ratio * 100);
  const gradient = settings.style === "gradient";

  return (
    <>
      {gradient && !flat && <LevelGradient color={color} />}
      {gradient && flat && (
        <span className="lw__gl" style={{ background: color }} aria-hidden />
      )}
      <div
        className={cn("w__in lw", {
          "lw--grad": gradient && !flat,
          "lw--solid": gradient && flat,
          "lw--ink": gradient && flat && needsInk(color),
        })}
      >
        <span className="lbl">{label}</span>
        <div className="lw__grp">
          <span className="big">{progress.level}</span>
          {gradient ? (
            <div className="lw__track">
              <i style={{ width: `${percent}%` }} />
            </div>
          ) : (
            <svg
              className="lw__bar"
              viewBox="0 0 240 4"
              preserveAspectRatio="none"
              aria-hidden
            >
              {levelBar(ratio, color, flat).map((r) => (
                <rect
                  key={`${r.x}-${r.y}-${r.w}`}
                  x={r.x}
                  y={r.y}
                  width={r.w}
                  height={r.h}
                  fill={r.c}
                />
              ))}
            </svg>
          )}
          <div className="lw__ft">
            <span>
              {isMax
                ? t("max_level")
                : t("widget_level_to_next", {
                    xp: formatNumber(Math.max(0, span - progress.xp)),
                    level: progress.level + 1,
                  })}
            </span>
            <span>{percent}%</span>
          </div>
        </div>
      </div>
    </>
  );
}
