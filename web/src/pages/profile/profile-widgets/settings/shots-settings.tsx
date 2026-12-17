import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import { ChevronDownIcon, XIcon } from "@primer/octicons-react";
import type { ProfileScreenshot } from "@types";
import { MAX_SHOTS, readScreenshotIds } from "../widgets/shots-widget";
import { useUserScreenshots } from "../widgets/use-user-screenshots";
import { SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";

interface ShotGroup {
  title: string;
  items: ProfileScreenshot[];
}

export function ShotsSettings({
  settings,
  onChange,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const ids = readScreenshotIds(settings);
  const { items, isLoading } = useUserScreenshots(ids);
  const [open, setOpen] = useState<Record<string, boolean>>({});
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

  const setIds = (next: string[]) => onChange({ screenshotIds: next });
  const toggle = (id: string) => {
    if (ids.includes(id)) {
      setIds(ids.filter((current) => current !== id));
      return;
    }
    if (full) return;
    setIds([...ids, id]);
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
        hint={t("widget_setting_screenshots_hint")}
      >
        {ids.length > 0 && (
          <div className="scs">
            {ids.map((id, index) => {
              const shot = byId.get(id);
              return (
                <div key={id} className={cn("sc", { "sc--big": index === 0 })}>
                  {shot?.thumbnailUrl && <img src={shot.thumbnailUrl} alt="" />}
                  <span className="sc__n">{index + 1}</span>
                  <button
                    type="button"
                    className="sc__x"
                    aria-label={t("widget_shots_remove")}
                    onClick={() => toggle(id)}
                  >
                    <XIcon size={12} className="ic" />
                  </button>
                </div>
              );
            })}
          </div>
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
    </>
  );
}
