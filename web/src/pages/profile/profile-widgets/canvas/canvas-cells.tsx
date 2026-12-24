import { useTranslation } from "react-i18next";
import cn from "classnames";
import { PlusIcon } from "@primer/octicons-react";
import {
  GRID_COLUMNS,
  occupied,
  type PlacedWidget,
} from "../layout/grid-model";
import type { CellTarget } from "./use-widget-actions";

interface CanvasCellsProps {
  placed: readonly PlacedWidget[];
  rows: number;
  target: CellTarget | null;
  onPick: (cell: CellTarget) => void;
}

export function CanvasCells({
  placed,
  rows,
  target,
  onPick,
}: Readonly<CanvasCellsProps>) {
  const { t } = useTranslation("user_profile");
  const taken = occupied(placed);
  const cells: CellTarget[] = [];
  for (let row = 1; row <= rows; row++) {
    for (let col = 1; col <= GRID_COLUMNS; col++) {
      if (!taken.has(`${col},${row}`)) cells.push({ col, row });
    }
  }

  return cells.map((cell) => {
    const isTarget = target?.col === cell.col && target?.row === cell.row;
    return (
      <button
        key={`${cell.col},${cell.row}`}
        type="button"
        className={cn("widget-canvas__cell", {
          "widget-canvas__cell--target": isTarget,
        })}
        style={{ gridColumn: cell.col, gridRow: cell.row }}
        onClick={(event) => {
          if (event.detail > 0) event.currentTarget.blur();
          onPick(cell);
        }}
        aria-label={t("widgets_cell_aria", cell)}
        title={t("widgets_cell_title")}
      >
        <PlusIcon size={16} />
        <span>
          {isTarget ? t("widgets_cell_target") : t("widgets_cell_add")}
        </span>
      </button>
    );
  });
}
