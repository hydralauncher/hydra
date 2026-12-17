import { useTranslation } from "react-i18next";
import cn from "classnames";
import { GRID_COLUMNS, sizeLabel, type WidgetSize } from "../layout/grid-model";

interface SizePickerProps {
  sizes: readonly WidgetSize[];
  current: { w: number; h: number };
  onPick: (size: WidgetSize) => void;
}

export function SizePicker({
  sizes,
  current,
  onPick,
}: Readonly<SizePickerProps>) {
  const { t } = useTranslation("user_profile");
  const rows = Math.max(2, ...sizes.map(([, h]) => h));
  return (
    <div
      className="size-picker"
      role="radiogroup"
      aria-label={t("widget_size")}
    >
      {sizes.map(([w, h]) => {
        const on = w === current.w && h === current.h;
        return (
          <button
            key={sizeLabel(w, h)}
            type="button"
            role="radio"
            aria-checked={on}
            className={cn("size-picker__option", {
              "size-picker__option--on": on,
            })}
            onClick={() => onPick([w, h])}
          >
            <i aria-hidden="true">
              {Array.from({ length: rows * GRID_COLUMNS }, (_, index) => (
                <b
                  key={index}
                  className={
                    index % GRID_COLUMNS < w &&
                    Math.floor(index / GRID_COLUMNS) < h
                      ? "on"
                      : undefined
                  }
                />
              ))}
            </i>
            {sizeLabel(w, h)}
          </button>
        );
      })}
    </div>
  );
}
