import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";

import type { HardwareFilterMode, SystemSpecs } from "@types";
import { getGpuScore } from "@shared";
import { RecompilationFilterToggle } from "./recompilation-filter-toggle";

import "./hardware-compatibility-toggle.scss";

export const HARDWARE_FILTER_COLOR = "hsl(140deg 45% 40%)";

const MODES: HardwareFilterMode[] = ["minimum", "relaxed"];

export interface HardwareCompatibilityToggleProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  mode: HardwareFilterMode;
  onModeChange: (mode: HardwareFilterMode) => void;
}

const getMainGpuName = (specs: SystemSpecs) => {
  const ranked = [...specs.gpus].sort(
    (a, b) => (getGpuScore(b.name) ?? -1) - (getGpuScore(a.name) ?? -1)
  );
  return ranked[0]?.name ?? null;
};

export function HardwareCompatibilityToggle({
  checked,
  onChange,
  mode,
  onModeChange,
}: Readonly<HardwareCompatibilityToggleProps>) {
  const { t } = useTranslation("catalogue");
  const [specs, setSpecs] = useState<SystemSpecs | null>(null);

  useEffect(() => {
    window.electron
      .getSystemSpecs()
      .then(setSpecs)
      .catch((err) => console.error("Could not detect hardware", err));
  }, []);

  const summary = useMemo(() => {
    if (!specs) return null;

    const parts = [
      t("hardware_ram", { amount: Math.round(specs.totalMemoryGb) }),
    ];
    const gpu = getMainGpuName(specs);
    if (gpu) parts.push(gpu);

    return parts.join(" · ");
  }, [specs, t]);

  const hint =
    specs?.platform === "darwin"
      ? t("hardware_compatible_hint_mac")
      : t(`hardware_hint_${mode}`);

  return (
    <div className="hardware-compatibility-toggle">
      <RecompilationFilterToggle
        checked={checked}
        onChange={onChange}
        label={t("hardware_compatible_filter")}
        color={HARDWARE_FILTER_COLOR}
        tag={t("hardware_beta")}
      />

      {checked && (
        <>
          <p className="hardware-compatibility-toggle__beta-note" role="note">
            {t("hardware_beta_note")}
          </p>

          <div
            className="hardware-compatibility-toggle__modes"
            role="radiogroup"
            aria-label={t("hardware_compatible_filter")}
          >
            {MODES.map((option) => (
              <button
                key={option}
                type="button"
                role="radio"
                aria-checked={mode === option}
                className={cn("hardware-compatibility-toggle__mode", {
                  "hardware-compatibility-toggle__mode--active":
                    mode === option,
                })}
                onClick={() => onModeChange(option)}
              >
                {t(`hardware_mode_${option}`)}
              </button>
            ))}
          </div>

          {summary && (
            <span className="hardware-compatibility-toggle__summary">
              {t("hardware_detected", { specs: summary })}
            </span>
          )}
          <span className="hardware-compatibility-toggle__hint">{hint}</span>
        </>
      )}
    </div>
  );
}
