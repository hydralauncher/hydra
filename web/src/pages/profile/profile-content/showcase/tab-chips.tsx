import type { ReactNode } from "react";
import { Link } from "react-router";
import cn from "classnames";
import { useFormat } from "@renderer/hooks";
import { KEEP_SCROLL_STATE } from "@shared";
import "./tab-chips.scss";

interface TabChip {
  key: string;
  label: string;
  icon?: ReactNode;
  count?: number;
  isSelected: boolean;
  to?: string;
  onSelect?: () => void;
}

interface TabChipsProps {
  label: string;
  chips: TabChip[];
}

export function TabChips({ label, chips }: Readonly<TabChipsProps>) {
  const { formatNumber } = useFormat();

  return (
    <div className="showcase-chips" role="group" aria-label={label}>
      {chips.map((chip) => {
        const className = cn("showcase-chips__chip", {
          "showcase-chips__chip--counted": chip.count !== undefined,
          "showcase-chips__chip--selected": chip.isSelected,
        });
        const content = (
          <>
            {chip.icon}
            <span>{chip.label}</span>
            {chip.count !== undefined && (
              <span className="showcase-chips__count">
                {formatNumber(chip.count)}
              </span>
            )}
          </>
        );

        return chip.to ? (
          <Link
            key={chip.key}
            to={chip.to}
            replace
            state={KEEP_SCROLL_STATE}
            className={className}
            aria-current={chip.isSelected ? "page" : undefined}
            onClick={chip.onSelect}
          >
            {content}
          </Link>
        ) : (
          <button
            key={chip.key}
            type="button"
            className={className}
            aria-pressed={chip.isSelected}
            onClick={chip.onSelect}
          >
            {content}
          </button>
        );
      })}
    </div>
  );
}
