import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@renderer/components";
import { useFeature } from "@renderer/hooks";
import type { LibraryGame } from "@types";

import { MyScreenshotsDangerZone } from "./my-screenshots-danger-zone";

interface DangerZoneSectionProps {
  game: LibraryGame;
  deleting: boolean;
  onOpenRemoveFromLibrary: () => void;
}

interface DangerRowProps {
  label: string;
  description: string;
  disabled?: boolean;
  children: ReactNode;
}

/** One row of the table: what it is, what it does, and its action. */
function DangerRow({
  label,
  description,
  disabled = false,
  children,
}: Readonly<DangerRowProps>) {
  return (
    <div
      className={`game-options-modal__danger-row${
        disabled ? " game-options-modal__danger-row--disabled" : ""
      }`}
    >
      <strong className="game-options-modal__danger-row-label">{label}</strong>
      <span className="game-options-modal__danger-row-description">
        {description}
      </span>
      <div className="game-options-modal__danger-row-action">{children}</div>
    </div>
  );
}

export function DangerZoneSection({
  game,
  deleting,
  onOpenRemoveFromLibrary,
}: Readonly<DangerZoneSectionProps>) {
  const { t } = useTranslation("game_details");
  const { isFeatureEnabled, Feature } = useFeature();

  return (
    <div className="game-options-modal__danger-zone">
      <div className="game-options-modal__header">
        <h2>{t("danger_zone_section_title")}</h2>
        <h4 className="game-options-modal__danger-zone-description">
          {t("danger_zone_section_description")}
        </h4>
      </div>

      <div className="game-options-modal__danger-table">
        <DangerRow
          label={t("danger_library_label")}
          description={t("danger_library_description")}
          disabled={deleting}
        >
          <Button
            onClick={onOpenRemoveFromLibrary}
            theme="danger"
            disabled={deleting}
          >
            {t("danger_remove")}
          </Button>
        </DangerRow>
      </div>

      {isFeatureEnabled(Feature.Screenshots) ? (
        <MyScreenshotsDangerZone shop={game.shop} objectId={game.objectId} />
      ) : null}
    </div>
  );
}
