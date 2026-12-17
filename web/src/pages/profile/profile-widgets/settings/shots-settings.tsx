import {
  useMemo,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { ChevronDownIcon, SearchIcon, XIcon } from "@primer/octicons-react";
import type { ProfileScreenshot } from "@types";
import { mosaic } from "../widgets/shot-mosaic";
import { shotBox } from "../widgets/shots-widget";
import {
  DEFAULT_CROP,
  MAX_SHOTS,
  MAX_ZOOM,
  MIN_ZOOM,
  SHOT_FX,
  cropOf,
  cropStyle,
  hasBigSide,
  readShotsSettings,
  type ShotCrop,
} from "../widgets/shots-settings-model";
import { useUserScreenshots } from "../widgets/use-user-screenshots";
import { Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";
import "../widgets/shot-fx.scss";

interface ShotGroup {
  title: string;
  items: ProfileScreenshot[];
}

const DRAG_THRESHOLD = 5;
const ZOOM_STEP = 0.05;

const clamp = (value: number, min: number, max: number) =>
  Math.min(max, Math.max(min, value));

const roundTenth = (value: number) => Math.round(value * 10) / 10;

const CROP_FRAME_MAX_HEIGHT = 220;

function trackPointer(
  onMove: (event: PointerEvent) => void,
  onEnd?: () => void
) {
  const move = (event: PointerEvent) => {
    if (event.buttons === 0) {
      end();
      return;
    }
    onMove(event);
  };
  const end = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", end);
    window.removeEventListener("pointercancel", end);
    window.removeEventListener("blur", end);
    onEnd?.();
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", end);
  window.addEventListener("pointercancel", end);
  window.addEventListener("blur", end);
}

export function ShotsSettings({
  settings,
  size,
  onChange,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const config = readShotsSettings(settings);
  const { ids, crops } = config;
  const { items, isLoading } = useUserScreenshots(ids);
  const [open, setOpen] = useState<Record<string, boolean>>({});
  const [cropId, setCropId] = useState<string | null>(null);
  const movedRef = useRef(false);
  const full = ids.length >= MAX_SHOTS;

  const byId = useMemo(
    () => new Map(items.map((item) => [item.id, item])),
    [items]
  );
  const groups = useMemo(() => {
    const map = new Map<string, ShotGroup>();
    for (const item of items) {
      const title = item.gameTitle ?? t("widget_shots_other_game");
      const group = map.get(title) ?? { title, items: [] };
      group.items.push(item);
      map.set(title, group);
    }
    return [...map.values()];
  }, [items, t]);

  const box = shotBox(size);
  const wide = box.width >= box.height;
  const tiles = mosaic(ids.length, wide, config.big === "end");
  const activeCrop = cropId && ids.includes(cropId) ? cropId : null;
  const cropIndex = activeCrop ? ids.indexOf(activeCrop) : -1;
  const crop = activeCrop ? cropOf(crops, activeCrop) : DEFAULT_CROP;
  const frameRatio =
    cropIndex > -1
      ? (tiles[cropIndex].w * box.width) / (tiles[cropIndex].h * box.height)
      : 1;
  const cropImage = activeCrop ? byId.get(activeCrop)?.imageUrl : null;
  const fxImage = ids[0] ? byId.get(ids[0])?.thumbnailUrl : null;

  const toggle = (id: string) => {
    if (ids.includes(id)) {
      onChange({ screenshotIds: ids.filter((current) => current !== id) });
      if (cropId === id) setCropId(null);
      return;
    }
    if (full) return;
    onChange({ screenshotIds: [...ids, id] });
  };

  const setCrop = (patch: Partial<ShotCrop>) => {
    if (!activeCrop) return;
    onChange({
      crops: { ...crops, [activeCrop]: { ...crop, ...patch } },
    });
  };

  const startReorder = (event: ReactPointerEvent, id: string) => {
    if (event.button !== 0) return;
    const strip = event.currentTarget.parentElement;
    if (!strip) return;
    const startX = event.clientX;
    const startY = event.clientY;
    let order = ids;
    movedRef.current = false;
    const move = (moveEvent: PointerEvent) => {
      if (
        !movedRef.current &&
        Math.abs(moveEvent.clientX - startX) +
          Math.abs(moveEvent.clientY - startY) <
          DRAG_THRESHOLD
      ) {
        return;
      }
      movedRef.current = true;
      const chips = [...strip.querySelectorAll<HTMLElement>("[data-shot]")];
      let to = chips.length - 1;
      for (let index = 0; index < chips.length; index++) {
        const rect = chips[index].getBoundingClientRect();
        if (
          (moveEvent.clientY < rect.bottom &&
            moveEvent.clientX < rect.left + rect.width / 2) ||
          moveEvent.clientY < rect.top
        ) {
          to = index;
          break;
        }
      }
      const from = order.indexOf(id);
      if (from < 0 || from === to) return;
      const next = [...order];
      next.splice(from, 1);
      next.splice(to, 0, id);
      order = next;
      onChange({ screenshotIds: next });
    };
    trackPointer(move, () => {
      setTimeout(() => {
        movedRef.current = false;
      }, 0);
    });
  };

  const startPan = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    const frame = event.currentTarget.getBoundingClientRect();
    const startX = event.clientX;
    const startY = event.clientY;
    const start = crop;
    const move = (moveEvent: PointerEvent) => {
      const k = 100 / start.z;
      setCrop({
        x: clamp(
          roundTenth(
            start.x - ((moveEvent.clientX - startX) / frame.width) * k
          ),
          0,
          100
        ),
        y: clamp(
          roundTenth(
            start.y - ((moveEvent.clientY - startY) / frame.height) * k
          ),
          0,
          100
        ),
      });
    };
    trackPointer(move);
  };

  return (
    <>
      <SettingField
        label={
          <>
            {t("widget_shots_selected")}
            <em className="fl__n">
              {t("widget_shots_selected_count", {
                count: ids.length,
                max: MAX_SHOTS,
              })}
            </em>
          </>
        }
        hint={t("widget_shots_selected_hint")}
      >
        {ids.length === 0 && (
          <p className="phint">{t("widget_shots_pick_hint")}</p>
        )}
        {ids.length > 0 && (
          <div className="scs">
            {ids.map((id, index) => {
              const shot = byId.get(id);
              return (
                <div
                  key={id}
                  data-shot={id}
                  role="button"
                  tabIndex={0}
                  title={t("widget_shots_chip_title")}
                  className={cn("sc", {
                    "sc--big": index === 0,
                    "sc--on": id === activeCrop,
                  })}
                  onPointerDown={(event) => startReorder(event, id)}
                  onClick={() => {
                    if (movedRef.current) return;
                    setCropId(id === activeCrop ? null : id);
                  }}
                  onKeyDown={(event) => {
                    if (event.key !== "Enter" && event.key !== " ") return;
                    event.preventDefault();
                    setCropId(id === activeCrop ? null : id);
                  }}
                >
                  {shot?.thumbnailUrl && (
                    <img
                      src={shot.thumbnailUrl}
                      alt=""
                      style={cropStyle(cropOf(crops, id))}
                    />
                  )}
                  <span className="sc__n">{index + 1}</span>
                  <button
                    type="button"
                    className="sc__x"
                    aria-label={t("widget_shots_remove")}
                    onPointerDown={(event) => event.stopPropagation()}
                    onClick={(event) => {
                      event.stopPropagation();
                      toggle(id);
                    }}
                  >
                    <XIcon size={12} className="ic" />
                  </button>
                </div>
              );
            })}
          </div>
        )}
        {activeCrop && (
          <div className="crop">
            <div className="crop__h">
              <b>
                {cropIndex === 0
                  ? t("widget_shots_crop_big")
                  : t("widget_shots_crop_n", { n: cropIndex + 1 })}
              </b>
              <span className="sp" />
              <button
                type="button"
                className="btn btn-sm"
                onClick={() => setCrop(DEFAULT_CROP)}
              >
                {t("widget_shots_crop_reset")}
              </button>
              <button
                type="button"
                className="btn btn-sm btn-primary"
                onClick={() => setCropId(null)}
              >
                {t("widgets_done")}
              </button>
            </div>
            <div
              className="crop__f"
              style={{
                aspectRatio: frameRatio.toFixed(3),
                width: `min(100%, ${Math.round(CROP_FRAME_MAX_HEIGHT * frameRatio)}px)`,
              }}
              title={t("widget_shots_crop_drag")}
              onPointerDown={startPan}
            >
              {cropImage && (
                <img src={cropImage} alt="" style={cropStyle(crop)} />
              )}
            </div>
            <label className="crop__z">
              <SearchIcon size={16} className="ic" />
              <input
                type="range"
                min={MIN_ZOOM}
                max={MAX_ZOOM}
                step={ZOOM_STEP}
                value={crop.z}
                aria-label={t("widget_shots_crop_zoom")}
                onChange={(event) => setCrop({ z: Number(event.target.value) })}
              />
            </label>
            <p className="phint">{t("widget_shots_crop_hint")}</p>
          </div>
        )}
        {hasBigSide(ids.length) && (
          <Segmented
            label={t("widget_shots_big")}
            value={config.big}
            onChange={(value) => onChange({ big: value })}
            options={
              wide
                ? [
                    { value: "start", label: t("widget_shots_big_left") },
                    { value: "end", label: t("widget_shots_big_right") },
                  ]
                : [
                    { value: "start", label: t("widget_shots_big_top") },
                    { value: "end", label: t("widget_shots_big_bottom") },
                  ]
            }
          />
        )}
      </SettingField>

      <SettingField label={t("widget_shots_yours")}>
        {groups.length === 0 && (
          <p className="phint">
            {isLoading ? t("widget_loading") : t("widget_shots_empty")}
          </p>
        )}
        <div className="sgl">
          {groups.map((group) => {
            const isOpen = !!open[group.title];
            const picked = group.items.filter((item) =>
              ids.includes(item.id)
            ).length;
            return (
              <div key={group.title}>
                <button
                  type="button"
                  className={cn("gg gg--sm", { "gg--open": isOpen })}
                  aria-expanded={isOpen}
                  onClick={() =>
                    setOpen((current) => ({
                      ...current,
                      [group.title]: !isOpen,
                    }))
                  }
                >
                  {group.items[0].thumbnailUrl && (
                    <img
                      className="gg__ic gg__ic--shot"
                      src={group.items[0].thumbnailUrl}
                      alt=""
                    />
                  )}
                  <span className="gg__t">
                    <b>{group.title}</b>
                    {picked > 0 && (
                      <span>
                        {t("widget_shots_group_selected", { count: picked })}
                      </span>
                    )}
                  </span>
                  <span className="gg__ln" aria-hidden="true" />
                  <span className="cnt">{group.items.length}</span>
                  <ChevronDownIcon size={16} className="ics gg__ch" />
                </button>
                {isOpen && (
                  <div className="optg optg--wide sgl__g">
                    {group.items.map((item) => {
                      const at = ids.indexOf(item.id);
                      const on = at > -1;
                      const dis = !on && full;
                      return (
                        <button
                          key={item.id}
                          type="button"
                          role="checkbox"
                          aria-checked={on}
                          aria-disabled={dis}
                          className={cn("opt", {
                            "opt-on": on,
                            "opt-dis": dis,
                          })}
                          onClick={() => toggle(item.id)}
                        >
                          <span className="opt__img">
                            {item.thumbnailUrl && (
                              <img src={item.thumbnailUrl} alt="" />
                            )}
                          </span>
                          <span className="opt__ck">{on ? at + 1 : ""}</span>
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
          className="fxg"
          role="radiogroup"
          aria-label={t("widget_shots_fx")}
        >
          {SHOT_FX.map((fx) => {
            const on = config.fx === fx;
            return (
              <button
                key={fx}
                type="button"
                role="radio"
                aria-checked={on}
                className={cn("fxo", { "fxo--on": on })}
                onClick={() => onChange({ fx })}
              >
                <span className="fxp">
                  {fxImage && <img src={fxImage} alt="" />}
                  <span className={`shot-fx shot-fx--${fx}`} />
                </span>
                <span className="fxo__t">
                  <b>{t(`widget_shots_fx_${fx}`)}</b>
                  <span>{t(`widget_shots_fx_${fx}_sub`)}</span>
                </span>
              </button>
            );
          })}
        </div>
      </SettingField>
    </>
  );
}
