import { allowedOptions, enumValues } from "../layout/layout-rules";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { ChevronDownIcon, ImageIcon, SearchIcon } from "@primer/octicons-react";
import cn from "classnames";
import type { ProfileScreenshot } from "@types";
import {
  cropOf,
  defaultCrop,
  maxShots,
  maxZoom,
  minZoom,
  hasBigSide,
  readShotsSettings,
  shotBox,
  type ShotCrop,
} from "../widgets/shots-settings-model";
import { useUserScreenshots } from "../widgets/use-user-screenshots";
import { ListEmpty } from "./list-empty";
import { Segmented, SettingField } from "./setting-controls";
import { ShotsMosaicEditor } from "./shots-mosaic-editor";
import type { WidgetSettingsProps } from "./settings-props";
import "../widgets/shot-fx.scss";
import "./shots-settings.scss";

const ZOOM_STEP = 0.05;

interface ShotGroup {
  title: string;
  items: ProfileScreenshot[];
}

export function ShotsSettings({
  settings,
  size,
  onChange,
  say,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const config = readShotsSettings(settings);
  const { ids, crops } = config;
  const { items, isLoading } = useUserScreenshots(ids, true);
  const [open, setOpen] = useState<Record<string, boolean>>({});
  const [cropId, setCropId] = useState<string | null>(null);

  const selected = useMemo(
    () => ids.flatMap((id) => items.filter((item) => item.id === id)),
    [ids, items]
  );

  const groups = useMemo(() => {
    const byGame = new Map<string, ShotGroup>();
    for (const item of items) {
      const title = item.gameTitle ?? t("widget_shots_other_game");
      const group = byGame.get(title) ?? { title, items: [] };
      group.items.push(item);
      byGame.set(title, group);
    }
    return [...byGame.values()];
  }, [items, t]);

  const fxPreview = (selected[0] ?? items[0])?.thumbnailUrl ?? null;
  const isFull = ids.length >= maxShots();
  const box = shotBox(size);
  const isWide = box.width >= box.height;
  const activeCrop = cropId && ids.includes(cropId) ? cropId : null;
  const crop = activeCrop ? cropOf(crops, activeCrop) : defaultCrop();

  const setIds = (next: string[]) => {
    const kept = Object.fromEntries(
      Object.entries(crops).filter(([id]) => next.includes(id))
    );
    onChange({ screenshotIds: next, crops: kept });
  };

  const setCrop = (id: string, value: ShotCrop) =>
    onChange({ crops: { ...crops, [id]: value } });

  const toggle = (id: string) => {
    if (ids.includes(id)) {
      setIds(ids.filter((item) => item !== id));
      if (activeCrop === id) setCropId(null);
    } else if (isFull) {
      say(t("widget_shots_max"));
    } else {
      setIds([...ids, id]);
    }
  };

  if (!isLoading && items.length === 0) {
    return (
      <ListEmpty
        icon={ImageIcon}
        title={t("widget_shots_empty_title")}
        text={t("widget_shots_empty_text")}
      />
    );
  }

  return (
    <>
      <SettingField
        label={t("widget_shots_selected")}
        count={t("widget_shots_selected_count", {
          count: ids.length,
          max: maxShots(),
        })}
        hint={t("widget_shots_selected_hint")}
      >
        {selected.length === 0 ? (
          <p className="widget-settings__hint">{t("widget_shots_pick_hint")}</p>
        ) : (
          <ShotsMosaicEditor
            shots={selected}
            config={config}
            size={size}
            cropId={activeCrop}
            onCropId={setCropId}
            onOrder={setIds}
            onRemove={toggle}
            onCrop={setCrop}
          />
        )}

        {activeCrop && (
          <div className="shots-crop">
            <div className="shots-crop__head">
              <b>
                {ids.indexOf(activeCrop) === 0
                  ? t("widget_shots_crop_big")
                  : t("widget_shots_crop_n", {
                      n: ids.indexOf(activeCrop) + 1,
                    })}
              </b>
              <span>{t("widget_shots_crop_hint")}</span>
            </div>
            <label className="shots-crop__zoom">
              <SearchIcon size={16} />
              <input
                type="range"
                min={minZoom()}
                max={maxZoom()}
                step={ZOOM_STEP}
                value={crop.z}
                aria-label={t("widget_shots_crop_zoom")}
                onChange={(event) =>
                  setCrop(activeCrop, {
                    ...crop,
                    z: Number(event.target.value),
                  })
                }
              />
            </label>
            <div className="shots-crop__actions">
              <button
                type="button"
                className="shots-crop__button"
                onClick={() => setCrop(activeCrop, defaultCrop())}
              >
                {t("widget_shots_crop_reset")}
              </button>
              <button
                type="button"
                className="shots-crop__button shots-crop__button--primary"
                onClick={() => setCropId(null)}
              >
                {t("widget_shots_crop_done")}
              </button>
            </div>
          </div>
        )}

        {hasBigSide(selected.length) && (
          <Segmented
            label={t("widget_shots_big")}
            value={config.big}
            onChange={(big) => onChange({ big })}
            options={allowedOptions("shots", "big", [
              {
                value: "start",
                label: t(
                  isWide ? "widget_shots_big_left" : "widget_shots_big_top"
                ),
                glyph: `setting-glyph--shots-${isWide ? "h" : "v"}-start`,
              },
              {
                value: "end",
                label: t(
                  isWide ? "widget_shots_big_right" : "widget_shots_big_bottom"
                ),
                glyph: `setting-glyph--shots-${isWide ? "h" : "v"}-end`,
              },
            ])}
          />
        )}
      </SettingField>

      <SettingField label={t("widget_shots_yours")}>
        <div className="shots-groups">
          {groups.map((group) => {
            const isOpen = Boolean(open[group.title]);
            const picked = group.items.filter((item) =>
              ids.includes(item.id)
            ).length;
            return (
              <div key={group.title}>
                <button
                  type="button"
                  className={cn("shots-groups__head", {
                    "shots-groups__head--open": isOpen,
                  })}
                  aria-expanded={isOpen}
                  onClick={() =>
                    setOpen((state) => ({ ...state, [group.title]: !isOpen }))
                  }
                >
                  <img
                    className="shots-groups__icon"
                    src={
                      group.items[0].gameIconUrl ??
                      group.items[0].thumbnailUrl ??
                      undefined
                    }
                    alt=""
                  />
                  <span className="shots-groups__title">
                    <b>{group.title}</b>
                    {picked > 0 && (
                      <span>
                        {t("widget_shots_group_selected", { count: picked })}
                      </span>
                    )}
                  </span>
                  <span className="shots-groups__line" aria-hidden />
                  <span className="shots-groups__count">
                    {group.items.length}
                  </span>
                  <ChevronDownIcon
                    size={16}
                    className="shots-groups__chevron"
                  />
                </button>
                {isOpen && (
                  <div className="shots-groups__grid">
                    {group.items.map((item) => {
                      const at = ids.indexOf(item.id);
                      const isOn = at > -1;
                      const isDisabled = !isOn && isFull;
                      return (
                        <button
                          key={item.id}
                          type="button"
                          role="checkbox"
                          aria-checked={isOn}
                          aria-disabled={isDisabled}
                          className={cn("shots-groups__option", {
                            "shots-groups__option--on": isOn,
                            "shots-groups__option--disabled": isDisabled,
                          })}
                          onClick={() => toggle(item.id)}
                        >
                          <span className="shots-groups__thumb">
                            <img src={item.thumbnailUrl ?? undefined} alt="" />
                          </span>
                          <span className="shots-groups__check">
                            {isOn ? at + 1 : ""}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      </SettingField>

      <SettingField
        label={t("widget_shots_fx")}
        hint={t("widget_shots_fx_hint")}
      >
        <div
          className="shots-fx"
          role="radiogroup"
          aria-label={t("widget_shots_fx")}
        >
          {enumValues("shots", "fx").map((fx) => (
            <button
              key={fx}
              type="button"
              role="radio"
              aria-checked={config.fx === fx}
              className={cn("shots-fx__option", {
                "shots-fx__option--on": config.fx === fx,
              })}
              onClick={() => onChange({ fx })}
            >
              <span className="shots-fx__preview">
                {fxPreview && <img src={fxPreview} alt="" />}
                <span className={`shot-fx shot-fx--${fx}`} />
              </span>
              <span className="shots-fx__text">
                <b>{t(`widget_shots_fx_${fx}`)}</b>
                <span>{t(`widget_shots_fx_${fx}_sub`)}</span>
              </span>
            </button>
          ))}
        </div>
      </SettingField>
    </>
  );
}
