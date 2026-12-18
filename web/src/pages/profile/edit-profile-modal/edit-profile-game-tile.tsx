import { useTranslation } from "react-i18next";
import type { UserGame } from "@types";
import { useGameArtwork } from "../profile-widgets/widgets/use-game-artwork";
import { EditProfileTile } from "./edit-profile-tile";

const ART_LIMIT = 3;

interface EditProfileGameTileProps {
  game: UserGame;
  kind: "icons" | "heroes";
  onPick: (url: string) => void;
}

export function EditProfileGameTile({
  game,
  kind,
  onPick,
}: Readonly<EditProfileGameTileProps>) {
  const { t } = useTranslation("user_profile");
  const options = useGameArtwork(game, kind, ART_LIMIT);
  const art = options?.[0];

  if (!art) return null;

  return (
    <EditProfileTile
      label={game.title}
      sub={t("edit_profile_game_sub")}
      isOn={false}
      isWide={kind === "heroes"}
      onClick={() => onPick(art.url)}
    >
      <img src={art.thumb} alt="" />
    </EditProfileTile>
  );
}
