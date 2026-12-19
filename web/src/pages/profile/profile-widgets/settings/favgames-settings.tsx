import { allowedOptions } from "../layout/layout-rules";
import { useTranslation } from "react-i18next";
import { gameKey, gameLogo } from "../widgets/game-art";
import { readFavgamesSettings } from "../widgets/favgames-settings-model";
import { useFavoriteGame } from "../widgets/use-favorite-game";
import { useProfileGames } from "../widgets/use-profile-games";
import { FavgamesArtPicker } from "./favgames-art-picker";
import { GamePicker } from "./game-picker";
import { CheckRow, Segmented, SettingField } from "./setting-controls";
import type { WidgetSettingsProps } from "./settings-props";
import "./favgames-settings.scss";

export function FavgamesSettings({
  settings,
  size,
  onChange,
  say,
}: Readonly<WidgetSettingsProps>) {
  const { t } = useTranslation("user_profile");
  const config = readFavgamesSettings(settings);
  const games = useProfileGames();
  const current = useFavoriteGame(config.game);
  const hasLogo = Boolean(current && gameLogo(current));
  const isTall = size.w < size.h;

  return (
    <>
      <SettingField
        label={t("widget_setting_game")}
        hint={t("widget_setting_game_hint")}
      >
        <GamePicker
          games={games}
          selectedKey={current ? gameKey(current) : null}
          onPick={(game) =>
            onChange({
              game: { shop: game.shop, objectId: game.objectId },
              hero: undefined,
              cover: undefined,
            })
          }
        />
      </SettingField>

      <SettingField label={t("widget_setting_style")}>
        <Segmented
          label={t("widget_setting_style")}
          value={config.style}
          onChange={(style) => onChange({ style })}
          options={allowedOptions("favgames", "style", [
            {
              value: "art",
              label: t("widget_style_art"),
              glyph: "setting-glyph--fav-art",
            },
            {
              value: "card",
              label: t("widget_style_card"),
              glyph: "setting-glyph--fav-card",
            },
          ])}
        />
      </SettingField>

      <SettingField label={t("widget_setting_title")}>
        <Segmented
          label={t("widget_setting_title")}
          value={hasLogo ? config.title : "name"}
          onChange={(title) => onChange({ title })}
          options={allowedOptions("favgames", "title", [
            { value: "name", label: t("widget_title_name") },
            {
              value: "logo",
              label: t("widget_title_logo"),
              isDisabled: !hasLogo,
              title: hasLogo ? undefined : t("widget_no_logo"),
              onBlocked: () =>
                say(t("widget_no_logo_toast", { game: current?.title ?? "" })),
            },
          ])}
        />
        <CheckRow
          label={t("widget_setting_stats")}
          checked={config.stats}
          onChange={(stats) => onChange({ stats })}
        />
      </SettingField>

      {current && (
        <FavgamesArtPicker
          game={current}
          isTall={isTall}
          value={isTall ? config.cover : config.hero}
          onPick={(url) =>
            onChange({ [isTall ? "cover" : "hero"]: url ?? undefined })
          }
        />
      )}
    </>
  );
}
