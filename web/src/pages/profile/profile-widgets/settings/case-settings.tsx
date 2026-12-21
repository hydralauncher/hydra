import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { allowedOptions } from "../layout/layout-rules";
import type { GameCase } from "../widgets/case/case-api";
import {
  hasCaptionRoom,
  isLogoReadable,
  logoSize,
} from "../widgets/case/case-layout";
import {
  readCaseSettings,
  scansOf,
  type CaseSettings as CaseConfig,
} from "../widgets/case/case-settings-model";
import {
  consoleLabel,
  joinDetails,
  regionKey,
} from "../widgets/case/case-text";
import { useCaseLogo, useGameCase } from "../widgets/case/use-game-case";
import type { CaseLogo } from "../widgets/case/engine/logo.js";
import { CaseGamePicker } from "./case-game-picker";
import { CheckRow, Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";
import "./case-settings.scss";

const TYPE = "case";

function captionNote(
  logo: CaseLogo | null | undefined,
  size: { w: number; h: number }
) {
  if (!hasCaptionRoom(size)) return "widget_case_note_room";
  if (logo === undefined) return null;
  if (!logo) return "widget_case_note_no_logo";
  if (logoSize(logo, size)) return null;
  return isLogoReadable(logo)
    ? "widget_case_note_logo_size"
    : "widget_case_note_logo_dark";
}

interface CaseOptionsProps extends Pick<
  WidgetSettingsProps,
  "size" | "say" | "onChange"
> {
  found: GameCase;
  config: CaseConfig;
}

function CaseOptions({
  found,
  config,
  size,
  onChange,
  say,
}: Readonly<CaseOptionsProps>) {
  const { t } = useTranslation("user_profile");
  const scans = scansOf(found, config.region);
  const logo = useCaseLogo(scans.logo);
  const note = captionNote(logo, size);
  const hasRoom = hasCaptionRoom(size);
  const hasLogo = hasRoom && note === null;
  const caption =
    config.caption === "logo" && !hasLogo ? "name" : config.caption;

  return (
    <>
      {found.regions.length > 1 && (
        <SettingField label={t("widget_case_region")}>
          <div className="case-options">
            <Segmented
              label={t("widget_case_region")}
              value={scans.region}
              onChange={(region) => onChange({ region })}
              options={allowedOptions(
                TYPE,
                "region",
                found.regions.map(({ region }) => ({
                  value: region,
                  label: t(regionKey(region) ?? region),
                }))
              )}
            />
          </div>
        </SettingField>
      )}

      <SettingField label={t("widget_case_angle")}>
        <div className="case-options">
          <Segmented
            label={t("widget_case_angle")}
            value={config.angle}
            onChange={(angle) => onChange({ angle })}
            options={allowedOptions(TYPE, "angle", [
              { value: "front", label: t("widget_case_angle_front") },
              { value: "quarter", label: t("widget_case_angle_quarter") },
              { value: "spine", label: t("widget_case_angle_spine") },
              { value: "back", label: t("widget_case_angle_back") },
            ])}
          />
        </div>
      </SettingField>

      <SettingField label={t("widget_case_motion")}>
        <CheckRow
          label={t("widget_case_turntable")}
          checked={config.turntable}
          onChange={(turntable) => onChange({ turntable })}
        />
        {scans.media && (
          <CheckRow
            label={t("widget_case_hover")}
            checked={config.hover}
            onChange={(hover) => onChange({ hover })}
          />
        )}
        <CheckRow
          label={t("widget_case_drag")}
          checked={config.drag}
          onChange={(drag) => onChange({ drag })}
        />
      </SettingField>

      <SettingField label={t("widget_case_condition")}>
        <Segmented
          label={t("widget_case_condition")}
          value={config.condition}
          onChange={(condition) => onChange({ condition })}
          options={allowedOptions(TYPE, "condition", [
            { value: "mint", label: t("widget_case_condition_mint") },
            { value: "played", label: t("widget_case_condition_played") },
            { value: "loved", label: t("widget_case_condition_loved") },
          ])}
        />
      </SettingField>

      <SettingField label={t("widget_case_background")}>
        <Segmented
          label={t("widget_case_background")}
          value={config.background}
          onChange={(background) => onChange({ background })}
          options={allowedOptions(TYPE, "background", [
            { value: "dots", label: t("widget_case_background_dots") },
            { value: "art", label: t("widget_case_background_art") },
            {
              value: "highlight",
              label: t("widget_case_background_highlight"),
            },
          ])}
        />
      </SettingField>

      <SettingField
        label={t("widget_case_caption")}
        hint={note ? t(note) : undefined}
      >
        {hasRoom && (
          <>
            <Segmented
              label={t("widget_case_caption")}
              value={caption}
              onChange={(value) => onChange({ caption: value })}
              options={allowedOptions(TYPE, "caption", [
                { value: "name", label: t("widget_case_caption_name") },
                {
                  value: "logo",
                  label: t("widget_case_caption_logo"),
                  isDisabled: !hasLogo,
                  onBlocked: () => note && say(t(note)),
                },
                { value: "none", label: t("widget_case_caption_none") },
              ])}
            />
            <CheckRow
              label={t("widget_case_details")}
              checked={config.details}
              onChange={(details) => onChange({ details })}
            />
          </>
        )}
      </SettingField>
    </>
  );
}

export function CaseSettings({
  widgetId,
  settings,
  size,
  onChange,
  say,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const config = readCaseSettings(settings);
  const loaded = useGameCase(widgetId, settings, config.game);
  const [isPicking, setIsPicking] = useState(false);
  const found = loaded.status === "ready" ? loaded.found : null;
  const cannotShow =
    loaded.status === "failed" || (!found && loaded.status === "ready");

  useEffect(() => setIsPicking(false), [widgetId]);

  if (isPicking || !config.game || cannotShow) {
    return (
      <CaseGamePicker
        selectedId={config.game?.objectId ?? null}
        onBack={found ? () => setIsPicking(false) : null}
        onPick={({ shop, objectId }) => {
          onChange({ game: { shop, objectId }, region: undefined });
          setIsPicking(false);
        }}
      />
    );
  }

  if (!found) return null;

  return (
    <>
      <SettingField label={t("widget_case_game")}>
        <button
          type="button"
          className="case-current"
          aria-label={t("widget_case_change_label", { title: found.title })}
          onClick={() => setIsPicking(true)}
        >
          <img
            src={scansOf(found, config.region).front}
            crossOrigin="anonymous"
            alt=""
          />
          <span className="case-current__text">
            <b>{found.title}</b>
            <span>
              {joinDetails([consoleLabel(found.platform), found.releaseYear])}
            </span>
          </span>
          <span className="case-current__change">
            {t("widget_case_change")}
          </span>
        </button>
      </SettingField>
      <CaseOptions
        found={found}
        config={config}
        size={size}
        onChange={onChange}
        say={say}
      />
    </>
  );
}
