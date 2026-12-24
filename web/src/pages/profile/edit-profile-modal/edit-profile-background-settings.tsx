import { useId } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import {
  BACKGROUND_BLUR_MAX,
  BACKGROUND_DIM_MAX,
  type ProfileBackgroundSettings,
} from "../profile-background/profile-background";
import "./edit-profile-background-settings.scss";

interface EditProfileBackgroundSettingsProps {
  value: ProfileBackgroundSettings;
  image: string | null;
  onChange: (value: ProfileBackgroundSettings) => void;
}

const MODES = [
  {
    mode: "BANNER",
    label: "edit_profile_mode_banner",
    sub: "edit_profile_mode_banner_sub",
  },
  {
    mode: "PAGE",
    label: "edit_profile_mode_page",
    sub: "edit_profile_mode_page_sub",
  },
] as const;

export function EditProfileBackgroundSettings({
  value,
  image,
  onChange,
}: Readonly<EditProfileBackgroundSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const name = useId();

  return (
    <div className="edit-profile-background">
      <div
        className="edit-profile-background__modes"
        role="radiogroup"
        aria-label={t("edit_profile_tab_background")}
      >
        {MODES.map(({ mode, label, sub }) => (
          <label
            key={mode}
            className={cn("edit-profile-background__mode", {
              "edit-profile-background__mode--on": value.mode === mode,
            })}
          >
            <input
              type="radio"
              name={name}
              checked={value.mode === mode}
              onChange={() => onChange({ ...value, mode })}
            />
            <span
              className={cn("edit-profile-background__sketch", {
                "edit-profile-background__sketch--page": mode === "PAGE",
              })}
              aria-hidden="true"
            >
              {image && <img src={image} alt="" />}
              <i />
              <i />
              <i />
              <i />
            </span>
            <span className="edit-profile-background__text">
              <b>{t(label)}</b>
              <span>{t(sub)}</span>
            </span>
          </label>
        ))}
      </div>

      {value.mode === "PAGE" && (
        <div className="edit-profile-background__sliders">
          <PercentSlider
            label={t("edit_profile_darken")}
            value={value.dim}
            max={BACKGROUND_DIM_MAX}
            onChange={(dim) => onChange({ ...value, dim })}
          />
          <PercentSlider
            label={t("edit_profile_blur")}
            value={value.blur}
            max={BACKGROUND_BLUR_MAX}
            onChange={(blur) => onChange({ ...value, blur })}
          />
        </div>
      )}
    </div>
  );
}

interface PercentSliderProps {
  label: string;
  value: number;
  max: number;
  onChange: (value: number) => void;
}

function PercentSlider({
  label,
  value,
  max,
  onChange,
}: Readonly<PercentSliderProps>) {
  return (
    <label className="edit-profile-background__slider">
      <span>
        {label}
        <em>{value}%</em>
      </span>
      <input
        type="range"
        min={0}
        max={max}
        value={value}
        onChange={(event) => onChange(Number(event.target.value))}
      />
    </label>
  );
}
