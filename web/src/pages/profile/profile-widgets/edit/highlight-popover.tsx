import { useTranslation } from "react-i18next";
import { CheckIcon } from "@primer/octicons-react";
import { isHexColor, type HighlightStyle } from "../layout/layout-document";

export const HIGHLIGHT_PRESETS = [
  ["#e6e7ec", "white"],
  ["#8a6cff", "violet"],
  ["#3b82f6", "blue"],
  ["#22c7ee", "cyan"],
  ["#14b8a6", "teal"],
  ["#22c55e", "green"],
  ["#a3e635", "lime"],
  ["#facc15", "yellow"],
  ["#f97316", "orange"],
  ["#ef4444", "red"],
  ["#ec4899", "pink"],
  ["#d946ef", "magenta"],
] as const;

interface HighlightPopoverProps {
  color: string;
  style: HighlightStyle;
  onChange: (color: string) => void;
  onStyleChange: (style: HighlightStyle) => void;
}

const STYLES: readonly HighlightStyle[] = ["tones", "flat"];

export function HighlightPopover({
  color,
  style,
  onChange,
  onStyleChange,
}: Readonly<HighlightPopoverProps>) {
  const { t } = useTranslation("user_profile");
  const current = color.toLowerCase();

  return (
    <div
      className="highlight-popover"
      role="dialog"
      aria-label={t("widgets_highlight_title")}
    >
      <div className="highlight-popover__head">
        <b>{t("widgets_highlight_title")}</b>
        <span>{t("widgets_highlight_subtitle")}</span>
      </div>
      <div
        className="highlight-popover__seg"
        role="radiogroup"
        aria-label={t("widgets_highlight_style")}
      >
        {STYLES.map((value) => (
          <button
            key={value}
            type="button"
            role="radio"
            aria-checked={style === value}
            onClick={() => onStyleChange(value)}
          >
            {t(`widgets_highlight_${value}`)}
          </button>
        ))}
      </div>
      <div className="highlight-popover__grid">
        {HIGHLIGHT_PRESETS.map(([preset, key]) => {
          const on = preset === current;
          return (
            <button
              key={preset}
              type="button"
              className="highlight-popover__swatch"
              style={{ background: preset }}
              aria-pressed={on}
              aria-label={t(`widgets_color_${key}`)}
              title={t(`widgets_color_${key}`)}
              onClick={() => onChange(preset)}
            >
              {on && <CheckIcon size={14} />}
            </button>
          );
        })}
      </div>
      <label className="highlight-popover__custom">
        <span
          className="highlight-popover__preview"
          style={{ background: color }}
        >
          <input
            type="color"
            value={isHexColor(color) ? color : "#8a6cff"}
            aria-label={t("widgets_highlight_custom_aria")}
            onInput={(event) => {
              const value = (event.target as HTMLInputElement).value;
              if (isHexColor(value)) onChange(value.toLowerCase());
            }}
          />
        </span>
        <span>{t("widgets_highlight_custom")}</span>
        <span className="highlight-popover__hex">{current}</span>
      </label>
    </div>
  );
}
