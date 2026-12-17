import { useState } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { isHexColor } from "../layout/layout-document";

export const HIGHLIGHT_PRESETS = [
  "#8b5cf6",
  "#3b82f6",
  "#06b6d4",
  "#16b195",
  "#22c55e",
  "#84cc16",
  "#eab308",
  "#f97316",
  "#ef4444",
  "#ec4899",
  "#d946ef",
  "#e2e8f0",
] as const;

interface HighlightPopoverProps {
  color: string;
  onChange: (color: string) => void;
}

export function HighlightPopover({
  color,
  onChange,
}: Readonly<HighlightPopoverProps>) {
  const { t } = useTranslation("user_profile");
  const [custom, setCustom] = useState(color);
  const isValid = isHexColor(custom);

  const submit = (value: string) => {
    setCustom(value);
    if (isHexColor(value)) onChange(value.toLowerCase());
  };

  return (
    <div
      className="highlight-popover"
      role="dialog"
      aria-label={t("widgets_highlight")}
    >
      <span className="highlight-popover__title">{t("widgets_highlight")}</span>
      <div className="highlight-popover__swatches">
        {HIGHLIGHT_PRESETS.map((preset) => (
          <button
            key={preset}
            type="button"
            className={cn("highlight-popover__swatch", {
              "highlight-popover__swatch--active":
                preset === color.toLowerCase(),
            })}
            style={{ background: preset }}
            aria-label={preset}
            aria-pressed={preset === color.toLowerCase()}
            onClick={() => submit(preset)}
          />
        ))}
      </div>
      <label className="highlight-popover__custom">
        <span>{t("widgets_highlight_custom")}</span>
        <span
          className="highlight-popover__preview"
          style={{ background: isValid ? custom : color }}
        />
        <input
          type="text"
          value={custom}
          maxLength={7}
          spellCheck={false}
          aria-invalid={!isValid}
          aria-label={t("widgets_highlight_custom")}
          onChange={(event) => submit(event.target.value)}
        />
      </label>
    </div>
  );
}
