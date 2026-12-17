import type { UserGame } from "@types";

export type ArtMode = "default" | "hero";

export const gameKey = (game: { shop: string; objectId: string }) =>
  `${game.shop}:${game.objectId}`;

export const gameCardArt = (game: UserGame, art: ArtMode = "default") => {
  const sources =
    art === "hero"
      ? [
          game.customLibraryHeroImageUrl,
          game.libraryHeroImageUrl,
          game.customLibraryImageUrl,
          game.libraryImageUrl,
          game.coverImageUrl,
        ]
      : [
          game.customLibraryImageUrl,
          game.libraryImageUrl,
          game.coverImageUrl,
          game.libraryHeroImageUrl,
        ];
  return sources.find((source) => Boolean(source?.trim())) ?? null;
};

export const gameLogo = (game: UserGame) =>
  game.customLogoImageUrl?.trim() || game.logoImageUrl?.trim() || null;

const firstImage = (sources: readonly (string | null | undefined)[]) =>
  sources.find((source) => Boolean(source?.trim())) ?? null;

export const gameCover = (game: UserGame) =>
  firstImage([
    game.coverImageUrl,
    game.customLibraryImageUrl,
    game.libraryImageUrl,
    game.libraryHeroImageUrl,
  ]);

export const gameHero = (game: UserGame) =>
  firstImage([
    game.customLibraryHeroImageUrl,
    game.libraryHeroImageUrl,
    game.customLibraryImageUrl,
    game.libraryImageUrl,
    game.coverImageUrl,
  ]);
