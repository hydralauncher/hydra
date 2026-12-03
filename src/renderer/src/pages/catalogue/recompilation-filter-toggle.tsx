import { useTranslation } from "react-i18next";
import cn from "classnames";

import "./recompilation-filter-toggle.scss";

export const RECOMPILATION_FILTER_COLOR = "#3e62c0";

export interface RecompilationFilterToggleProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  /** Defaults to the recompilations label */
  label?: string;
  color?: string;
  /** Small tag after the label, e.g. "Beta" */
  tag?: string;
}

export function RecompilationFilterToggle({
  checked,
  onChange,
  label,
  color = RECOMPILATION_FILTER_COLOR,
  tag,
}: Readonly<RecompilationFilterToggleProps>) {
  const { t } = useTranslation("catalogue");

  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      className={cn("recompilation-filter-toggle", {
        "recompilation-filter-toggle--checked": checked,
      })}
      onClick={() => onChange(!checked)}
    >
      <span
        className="recompilation-filter-toggle__orb"
        style={{ backgroundColor: color }}
        aria-hidden="true"
      />
      <span className="recompilation-filter-toggle__title">
        {label ?? t("recompilations_filter")}
      </span>
      {tag && <span className="recompilation-filter-toggle__tag">{tag}</span>}
      <span className="recompilation-filter-toggle__switch" aria-hidden="true">
        <span className="recompilation-filter-toggle__knob" />
      </span>
    </button>
  );
}
