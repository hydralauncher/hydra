import { useTranslation } from "react-i18next";
import { KebabHorizontalIcon, XIcon } from "@primer/octicons-react";

import { useFormat } from "@renderer/hooks";

export const usePositionLabel = (total: number | null) => {
  const { t } = useTranslation("screenshots");
  const { formatNumber } = useFormat();
  return (position: number) =>
    total === null
      ? formatNumber(position)
      : t("viewer_position", {
          position: formatNumber(position),
          total: formatNumber(total),
        });
};

interface ViewerTopBarProps {
  position: number | null;
  total: number | null;
  hasOptions: boolean;
  isOptionsOpen: boolean;
  onClose: () => void;
  onOptions: () => void;
}

export function ViewerTopBar({
  position,
  total,
  hasOptions,
  isOptionsOpen,
  onClose,
  onOptions,
}: Readonly<ViewerTopBarProps>) {
  const { t } = useTranslation(["screenshots", "recompilation"]);
  const getPositionLabel = usePositionLabel(total);

  return (
    <header className="phone-viewer__top-bar">
      <button
        type="button"
        className="phone-viewer__icon-button"
        aria-label={t("close")}
        onClick={onClose}
      >
        <XIcon size={24} />
      </button>
      <output className="phone-viewer__counter">
        {position !== null && getPositionLabel(position)}
      </output>
      {hasOptions && (
        <button
          type="button"
          className="phone-viewer__icon-button phone-viewer__icon-button--options"
          aria-label={t("more_actions", { ns: "recompilation" })}
          aria-haspopup="dialog"
          aria-expanded={isOptionsOpen}
          onClick={onOptions}
        >
          <KebabHorizontalIcon size={24} />
        </button>
      )}
    </header>
  );
}
