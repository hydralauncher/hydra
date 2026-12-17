import {
  useState,
  type CSSProperties,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { useTranslation } from "react-i18next";
import { CheckIcon, ChevronDownIcon } from "@primer/octicons-react";
import { isHexColor } from "../layout/layout-document";
import { hexToHsv, hsvToHex } from "./color";
import "./highlight-popover.scss";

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
  onChange: (color: string) => void;
  onCheckpoint: () => void;
  onPreview: (color: string) => void;
}

const MIN_CHANNEL = 0.02;

export function HighlightPopover({
  color,
  onChange,
  onCheckpoint,
  onPreview,
}: Readonly<HighlightPopoverProps>) {
  const { t } = useTranslation("user_profile");
  const [isCustomOpen, setIsCustomOpen] = useState(false);
  const [hexDraft, setHexDraft] = useState<string | null>(null);
  const [lastHue, setLastHue] = useState<number | null>(null);
  const current = color.toLowerCase();
  const [hsvHue, saturation, value] = hexToHsv(current);
  const isGrey = saturation < MIN_CHANNEL || value < MIN_CHANNEL;
  const hue = Math.round(isGrey && lastHue !== null ? lastHue : hsvHue);
  const pure = `hsl(${hue}, 100%, 50%)`;

  const handleSvDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    event.preventDefault();
    const rect = event.currentTarget.getBoundingClientRect();
    const at = (e: { clientX: number; clientY: number }) => {
      const s = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
      const v = Math.max(
        0,
        Math.min(1, 1 - (e.clientY - rect.top) / rect.height)
      );
      setHexDraft(null);
      setLastHue(hue);
      onPreview(hsvToHex(hue, s, v));
    };
    onCheckpoint();
    at(event);
    const up = () => {
      window.removeEventListener("pointermove", at);
      window.removeEventListener("pointerup", up);
    };
    window.addEventListener("pointermove", at);
    window.addEventListener("pointerup", up);
  };

  const handleHue = (next: number) => {
    const [s, v] =
      saturation < MIN_CHANNEL && value < MIN_CHANNEL
        ? [1, 1]
        : [Math.max(saturation, MIN_CHANNEL), Math.max(value, MIN_CHANNEL)];
    setLastHue(next);
    setHexDraft(null);
    onPreview(hsvToHex(next, s, v));
  };

  const handleHex = (raw: string) => {
    let next = raw.trim();
    if (next && !next.startsWith("#")) next = `#${next}`;
    setHexDraft(next.toUpperCase());
    if (isHexColor(next)) {
      setLastHue(hexToHsv(next)[0]);
      onChange(next.toLowerCase());
    }
  };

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
      <button
        type="button"
        className="highlight-popover__custom"
        aria-expanded={isCustomOpen}
        onClick={() => {
          setIsCustomOpen((open) => !open);
          setHexDraft(null);
        }}
      >
        <span
          className="highlight-popover__preview"
          style={{ background: current }}
        />
        <span>{t("widgets_highlight_custom")}</span>
        <span className="highlight-popover__hex">{current}</span>
        <ChevronDownIcon size={14} className="highlight-popover__chevron" />
      </button>
      {isCustomOpen && (
        <div className="color-picker">
          <div
            className="color-picker__sv"
            style={{
              background: `linear-gradient(to top, #000, transparent), linear-gradient(to right, #fff, ${pure})`,
            }}
            onPointerDown={handleSvDown}
            aria-hidden="true"
          >
            <i
              className="color-picker__thumb"
              style={{
                left: `${(saturation * 100).toFixed(1)}%`,
                top: `${((1 - value) * 100).toFixed(1)}%`,
                background: current,
              }}
            />
          </div>
          <input
            className="color-picker__hue"
            type="range"
            min={0}
            max={359}
            step={1}
            value={hue}
            aria-label={t("widgets_highlight_hue")}
            style={{ "--thumb": pure } as CSSProperties}
            onPointerDown={onCheckpoint}
            onKeyDown={onCheckpoint}
            onChange={(event) => handleHue(Number(event.target.value))}
          />
          <label className="color-picker__hex">
            <span>{t("widgets_highlight_hex")}</span>
            <input
              type="text"
              value={hexDraft ?? current.toUpperCase()}
              maxLength={7}
              spellCheck={false}
              autoComplete="off"
              aria-label={t("widgets_highlight_hex_aria")}
              onChange={(event) => handleHex(event.target.value)}
              onBlur={() => setHexDraft(null)}
            />
          </label>
        </div>
      )}
    </div>
  );
}
