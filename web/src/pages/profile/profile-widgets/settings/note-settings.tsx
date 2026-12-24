import { allowedOptions } from "../layout/layout-rules";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import {
  availablePapers,
  noteMaxLength,
  noteTitleMaxLength,
  readNoteSettings,
} from "../widgets/note-settings-model";
import { Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";
import "./note-settings.scss";

export function NoteSettings({
  settings,
  onChange,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const note = readNoteSettings(settings);

  return (
    <>
      <SettingField
        label={t("widget_note_text")}
        count={`${note.text.length}/${noteMaxLength()}`}
        hint={t("widget_note_text_hint")}
      >
        <textarea
          className="note-field note-field--area"
          rows={5}
          maxLength={noteMaxLength()}
          value={note.text}
          placeholder={t("widget_note_placeholder")}
          aria-label={t("widget_note_text")}
          onChange={(event) => onChange({ text: event.target.value })}
        />
      </SettingField>

      <SettingField
        label={t("widget_setting_title")}
        count={t("widget_note_optional")}
      >
        <input
          type="text"
          className="note-field"
          maxLength={noteTitleMaxLength()}
          value={note.title}
          placeholder={t("widget_note_title_placeholder")}
          aria-label={t("widget_setting_title")}
          onChange={(event) => onChange({ title: event.target.value })}
        />
      </SettingField>

      <SettingField label={t("widget_setting_style")}>
        <Segmented
          label={t("widget_setting_style")}
          value={note.style}
          onChange={(style) => onChange({ style })}
          options={allowedOptions("note", "style", [
            { value: "plain", label: t("widget_note_plain") },
            { value: "paper", label: t("widget_note_paper") },
            { value: "highlight", label: t("widget_note_highlight") },
          ])}
        />
        <p className="widget-settings__hint">
          {t(`widget_note_${note.style}_hint`)}
        </p>
      </SettingField>

      {note.style === "paper" && (
        <SettingField label={t("widget_note_paper")}>
          <div
            className="note-papers"
            role="radiogroup"
            aria-label={t("widget_note_paper")}
          >
            {availablePapers().map((paper) => {
              const label = t(`widget_note_paper_${paper.id}`);
              return (
                <button
                  key={paper.id}
                  type="button"
                  role="radio"
                  aria-checked={note.paper === paper.id}
                  aria-label={label}
                  title={label}
                  className={cn("note-papers__swatch", {
                    "note-papers__swatch--on": note.paper === paper.id,
                  })}
                  onClick={() => onChange({ paper: paper.id })}
                >
                  <i style={{ background: paper.background }} />
                </button>
              );
            })}
          </div>
        </SettingField>
      )}

      <SettingField label={t("widget_note_size")}>
        <Segmented
          label={t("widget_note_size")}
          value={note.size}
          onChange={(size) => onChange({ size })}
          options={allowedOptions("note", "size", [
            { value: "s", label: t("widget_note_size_s") },
            { value: "m", label: t("widget_note_size_m") },
            { value: "l", label: t("widget_note_size_l") },
          ])}
        />
      </SettingField>

      <SettingField label={t("widget_note_align")}>
        <Segmented
          label={t("widget_note_align")}
          value={note.align}
          onChange={(align) => onChange({ align })}
          options={allowedOptions("note", "align", [
            { value: "left", label: t("widget_note_align_left") },
            { value: "center", label: t("widget_note_align_center") },
            { value: "right", label: t("widget_note_align_right") },
          ])}
        />
      </SettingField>

      <SettingField label={t("widget_note_font")}>
        <div className="note-fonts">
          <Segmented
            label={t("widget_note_font")}
            value={note.font}
            onChange={(font) => onChange({ font })}
            options={allowedOptions("note", "font", [
              { value: "sans", label: "Noto Sans" },
              { value: "mono", label: "JetBrains Mono" },
              { value: "hand", label: t("widget_note_font_hand") },
            ])}
          />
        </div>
      </SettingField>
    </>
  );
}
