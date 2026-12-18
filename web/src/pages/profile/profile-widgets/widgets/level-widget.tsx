import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { useFormat } from "@renderer/hooks";
import { useProfileGamification } from "../../use-profile-gamification";
import { useHighlight } from "./highlight-context";
import { levelBar, mountLevelGradient, needsInk } from "./level-gradient";
import { readLevelStyle } from "./level-settings-model";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";
import "./widget-text.scss";
import "./level-widget.scss";

function LevelGradient({ color }: Readonly<{ color: string }>) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const colorRef = useRef(color);
  colorRef.current = color;
  const redrawRef = useRef<() => void>(() => {});

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return undefined;
    const mounted = mountLevelGradient(canvas, () => colorRef.current);
    redrawRef.current = mounted.redraw;
    return mounted.dispose;
  }, []);

  useEffect(() => {
    redrawRef.current();
  }, [color]);

  return <canvas className="level__fill" ref={canvasRef} aria-hidden />;
}

export function LevelWidget({ settings, isEditing }: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { formatNumber } = useFormat();
  const { level: progress } = useProfileGamification();
  const color = useHighlight();
  const label = t("widget_level_name");

  if (!progress) {
    return (
      <WidgetEmpty
        label={label}
        text={t(isEditing ? "widget_level_empty_owner" : "widget_level_empty")}
      />
    );
  }

  const style = readLevelStyle(settings);
  const isMax = progress.xpToNextLevel === null;
  const span = progress.xpToNextLevel ?? 0;
  const ratio = isMax ? 1 : Math.min(1, progress.xp / Math.max(1, span));
  const percent = Math.round(ratio * 100);

  return (
    <>
      {style === "gradient" && <LevelGradient color={color} />}
      {style === "color" && (
        <span className="level__fill" style={{ background: color }} />
      )}
      <div
        className={cn("level", `level--${style}`, {
          "level--ink": style === "color" && needsInk(color),
        })}
      >
        <span className="widget-text__label">{label}</span>
        <div className="level__group">
          <span className="level__number">{progress.level}</span>
          {style === "plain" ? (
            <svg
              className="level__bar"
              viewBox="0 0 240 4"
              preserveAspectRatio="none"
              aria-hidden
            >
              {levelBar(ratio, color).map((rect) => (
                <rect
                  key={`${rect.x}-${rect.y}-${rect.w}`}
                  x={rect.x}
                  y={rect.y}
                  width={rect.w}
                  height={rect.h}
                  fill={rect.c}
                />
              ))}
            </svg>
          ) : (
            <div className="level__track">
              <i style={{ width: `${percent}%` }} />
            </div>
          )}
          <div className="level__foot">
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
