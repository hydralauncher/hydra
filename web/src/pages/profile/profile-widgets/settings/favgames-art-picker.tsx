import { useTranslation } from "react-i18next";
import { CheckIcon } from "@primer/octicons-react";
import cn from "classnames";
import type { UserGame } from "@types";
import { ArtMedia } from "../widgets/art-media";
import { gameCover, gameHero } from "../widgets/game-art";
import { useGameArtwork } from "../widgets/use-game-artwork";
import { SettingField } from "./setting-controls";
import "./favgames-art-picker.scss";

interface FavgamesArtPickerProps {
  game: UserGame;
  isTall: boolean;
  value: string | null;
  onPick: (url: string | null) => void;
}

interface ArtOptionProps {
  src: string | null;
  label?: string;
  title: string;
  isOn: boolean;
  onPick: () => void;
}

function ArtOption({
  src,
  label,
  title,
  isOn,
  onPick,
}: Readonly<ArtOptionProps>) {
  return (
    <button
      type="button"
      role="radio"
      aria-checked={isOn}
      title={title}
      className={cn("fav-art__opt", { "fav-art__opt--on": isOn })}
      onClick={onPick}
    >
      <span className="fav-art__img">{src && <ArtMedia src={src} />}</span>
      {label && <span className="fav-art__label">{label}</span>}
      <span className="fav-art__check">
        <CheckIcon size={12} />
      </span>
    </button>
  );
}

export function FavgamesArtPicker({
  game,
  isTall,
  value,
  onPick,
}: Readonly<FavgamesArtPickerProps>) {
  const { t } = useTranslation("user_profile");
  const options = useGameArtwork(game, isTall ? "grids" : "heroes");
  const fallback = isTall ? gameCover(game) : gameHero(game);

  return (
    <SettingField
      label={t(isTall ? "widget_art_cover" : "widget_art_hero")}
      hint={t(isTall ? "widget_art_cover_hint" : "widget_art_hero_hint")}
    >
      <div
        className={cn("fav-art", isTall ? "fav-art--tall" : "fav-art--wide")}
        role="radiogroup"
        aria-label={t(isTall ? "widget_art_cover" : "widget_art_hero")}
      >
        <ArtOption
          src={fallback}
          label={t("widget_art_default")}
          title={t("widget_art_default")}
          isOn={value === null}
          onPick={() => onPick(null)}
        />
        {(options ?? []).map((option) => (
          <ArtOption
            key={option.id}
            src={option.thumb}
            title={t(isTall ? "widget_art_cover" : "widget_art_hero")}
            isOn={value === option.url}
            onPick={() => onPick(option.url)}
          />
        ))}
      </div>
    </SettingField>
  );
}
