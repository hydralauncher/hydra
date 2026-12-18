import type { CSSProperties } from "react";
import { hexMix, linearLuminance } from "./level-gradient";

const SECONDS_PER_HOUR = 3600;
const BASE = "#1c1c1c";
const DARK_ACCENT_LUMINANCE = 0.12;
const DARK_ACCENT_LIFT = 0.35;
const TONE_MIX = [0.78, 0.56, 0.3, 0];

export const activityLevel = (seconds: number) => {
  if (seconds <= 0) return 0;
  if (seconds < SECONDS_PER_HOUR) return 1;
  if (seconds < 3 * SECONDS_PER_HOUR) return 2;
  if (seconds < 6 * SECONDS_PER_HOUR) return 3;
  return 4;
};

export function activityTones(accent: string): CSSProperties {
  const top =
    linearLuminance(accent) < DARK_ACCENT_LUMINANCE
      ? hexMix(accent, "#ffffff", DARK_ACCENT_LIFT)
      : accent;
  return Object.fromEntries(
    TONE_MIX.map((mix, index) => [
      `--tone-${index + 1}`,
      mix ? hexMix(top, BASE, mix) : top,
    ])
  ) as CSSProperties;
}
