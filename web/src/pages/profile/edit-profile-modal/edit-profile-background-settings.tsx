import { useId } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import type { ProfileBackgroundMode } from "@types";
import {
  BACKGROUND_BLUR_MAX,
  BACKGROUND_DIM_MAX,
  BACKGROUND_DIM_MIN,
  type ProfileBackgroundSettings,
} from "../profile-background/profile-background";
import { EditProfileTile } from "./edit-profile-tile";
import "./edit-profile-background-settings.scss";

interface BackgroundSettingsProps {
  value: ProfileBackgroundSettings;
  onChange: (value: ProfileBackgroundSettings) => void;
}

const MODES: { mode: ProfileBackgroundMode; label: string }[] = [
  { mode: "BANNER", label: "edit_profile_mode_banner" },
  { mode: "FADE", label: "edit_profile_mode_fade" },
  { mode: "PAGE", label: "edit_profile_mode_page" },
];

export function EditProfileLayouts({
  value,
  image,
  onChange,
}: Readonly<BackgroundSettingsProps & { image: string | null }>) {
  const { t } = useTranslation("user_profile");

  return (
    <div
      className="edit-profile-media__cards"
      role="group"
      aria-label={t("edit_profile_layout")}
    >
      {MODES.map(({ mode, label }) => (
        <EditProfileTile
          key={mode}
          label={t(label)}
          isOn={value.mode === mode}
          hasName
          onClick={() => onChange({ ...value, mode })}
        >
          <span
            className={cn(
              "edit-profile-background__sketch",
              `edit-profile-background__sketch--${mode.toLowerCase()}`,
              { "edit-profile-background__sketch--panel": value.hasPanel }
            )}
            aria-hidden="true"
          >
            <span className="edit-profile-background__sketch-image">
              {image && <img src={image} alt="" />}
            </span>
            <span className="edit-profile-background__sketch-body">
              <i />
              <i />
              <i />
              <b />
              <b />
              <b />
            </span>
          </span>
        </EditProfileTile>
      ))}
    </div>
  );
}

export function EditProfileBackgroundOptions({
  value,
  hasImage,
  isDisabled,
  onChange,
}: Readonly<
  BackgroundSettingsProps & { hasImage: boolean; isDisabled: boolean }
>) {
  const { t } = useTranslation("user_profile");
  const panelLabelId = useId();

  return (
    <fieldset
      className="edit-profile-background__options"
      disabled={isDisabled}
    >
      <div className="edit-profile-background__row">
        <span id={panelLabelId}>{t("edit_profile_panel")}</span>
        <button
          type="button"
          role="switch"
          aria-checked={value.hasPanel}
          aria-labelledby={panelLabelId}
          className="edit-profile-background__switch"
          onClick={() => onChange({ ...value, hasPanel: !value.hasPanel })}
        />
      </div>
      {value.mode !== "NONE" && hasImage && (
        <>
          <PercentSlider
            label={t("edit_profile_darken")}
            value={value.dim}
            min={BACKGROUND_DIM_MIN}
            max={BACKGROUND_DIM_MAX}
            onChange={(dim) => onChange({ ...value, dim })}
          />
          <PercentSlider
            label={t("edit_profile_blur")}
            value={value.blur}
            max={BACKGROUND_BLUR_MAX}
            onChange={(blur) => onChange({ ...value, blur })}
          />
        </>
      )}
    </fieldset>
  );
}

interface PercentSliderProps {
  label: string;
  value: number;
  min?: number;
  max: number;
  onChange: (value: number) => void;
}

function PercentSlider({
  label,
  value,
  min = 0,
  max,
  onChange,
}: Readonly<PercentSliderProps>) {
  return (
    <label className="edit-profile-background__row">
      <span>{label}</span>
      <input
        type="range"
        min={min}
        max={max}
        value={value}
        onChange={(event) => onChange(Number(event.target.value))}
      />
      <em>{value}%</em>
    </label>
  );
}
