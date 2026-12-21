import type { ReactNode } from "react";
import { Link as RouterLink } from "react-router";
import { buildGameDetailsPath } from "@renderer/helpers";
import type { UserGame } from "@types";

interface GameLinkProps {
  game: Pick<UserGame, "shop" | "objectId" | "title">;
  isEditing: boolean;
  className: string;
  children: ReactNode;
}

export function GameLink({
  game,
  isEditing,
  className,
  children,
}: Readonly<GameLinkProps>) {
  if (isEditing) return <div className={className}>{children}</div>;
  return (
    <RouterLink to={buildGameDetailsPath(game)} className={className}>
      {children}
    </RouterLink>
  );
}
