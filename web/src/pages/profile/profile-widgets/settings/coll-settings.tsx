import { useTranslation } from "react-i18next";
import { CheckIcon } from "@primer/octicons-react";
import cn from "classnames";
import { CollStack } from "../widgets/coll-stack";
import { readCollSettings } from "../widgets/coll-settings-model";
import { useProfileCollections } from "../widgets/use-profile-collections";
import { CheckRow, Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";
import "../widgets/coll-widget.scss";
import "./coll-settings.scss";

const LIST_COVERS = 3;

export function CollSettings({
  settings,
  onChange,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const collections = useProfileCollections() ?? [];
  const config = readCollSettings(settings);
  const current = config.collectionId ?? collections[0]?.id ?? null;

  return (
    <>
      <SettingField
        label={t("widget_coll_name")}
        hint={t("widget_coll_pick_hint")}
      >
        {collections.length === 0 ? (
          <p className="widget-settings__hint">{t("widget_coll_empty")}</p>
        ) : (
          <div
            className="coll-list"
            role="radiogroup"
            aria-label={t("widget_coll_name")}
          >
            {collections.map((collection) => {
              const isOn = collection.id === current;
              return (
                <button
                  key={collection.id}
                  type="button"
                  role="radio"
                  aria-checked={isOn}
                  className={cn("coll-list__row", {
                    "coll-list__row--on": isOn,
                  })}
                  onClick={() => onChange({ collectionId: collection.id })}
                >
                  <CollStack
                    covers={collection.covers.slice(0, LIST_COVERS)}
                    className="coll-list__stack"
                  />
                  <span className="coll-list__text">
                    <b>{collection.name}</b>
                    <span>
                      {t("widget_coll_games", {
                        count: collection.gamesCount,
                      })}
                    </span>
                  </span>
                  {isOn && <CheckIcon size={16} className="coll-list__check" />}
                </button>
              );
            })}
          </div>
        )}
      </SettingField>

      <SettingField label={t("widget_setting_look")}>
        <Segmented
          label={t("widget_setting_look")}
          value={config.look}
          onChange={(look) => onChange({ look })}
          options={[
            { value: "fan", label: t("widget_coll_look_fan") },
            { value: "grid", label: t("widget_coll_look_grid") },
          ]}
        />
        <CheckRow
          label={t("widget_coll_show_name")}
          checked={config.showName}
          onChange={(showName) => onChange({ showName })}
        />
      </SettingField>
    </>
  );
}
