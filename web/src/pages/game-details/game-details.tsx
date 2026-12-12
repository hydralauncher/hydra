import { useNavigate, useParams } from "react-router";

import type { GameShop } from "@types";
import { getGameTitleHint } from "@shared";

import { ConfirmationModal } from "@renderer/components";
import { useDocumentTitle } from "@renderer/hooks/use-document-title";

import { useTranslation } from "react-i18next";
import { SkeletonTheme } from "react-loading-skeleton";
import { GameDetailsSkeleton } from "./game-details-skeleton";

import { GameDetailsContent } from "./game-details-content";
import {
  GameDetailsContextConsumer,
  GameDetailsContextProvider,
} from "@renderer/context";
import { GameOptionsModal, RepacksModal } from "./modals";
import { CanonicalGamePath } from "./canonical-game-path";
import "./game-details.scss";
import "./hero.scss";

// Names the tab after the game once it has loaded.
function GameDocumentTitle({ title }: Readonly<{ title: string | null }>) {
  useDocumentTitle(title);
  return null;
}

export default function GameDetails() {
  const { objectId, shop } = useParams();

  const gameTitle = getGameTitleHint(shop!, objectId!);

  const { t } = useTranslation("game_details");

  const navigate = useNavigate();

  return (
    <GameDetailsContextProvider
      gameTitle={gameTitle}
      shop={shop! as GameShop}
      objectId={objectId!}
    >
      <GameDetailsContextConsumer>
        {({
          isLoading,
          game,
          gameTitle,
          shopDetails,
          showRepacksModal,
          showGameOptionsModal,
          gameOptionsInitialCategory,
          hasNSFWContentBlocked,
          setHasNSFWContentBlocked,
          setShowRepacksModal,
          setShowGameOptionsModal,
          setGameOptionsInitialCategory,
        }) => {
          const handleNSFWContentRefuse = () => {
            setHasNSFWContentBlocked(false);
            navigate(-1);
          };

          return (
            <SkeletonTheme baseColor="#1c1c1c" highlightColor="#444">
              <CanonicalGamePath
                title={isLoading ? "" : (shopDetails?.name ?? gameTitle)}
              />
              <GameDocumentTitle title={isLoading ? null : gameTitle || null} />

              {isLoading ? <GameDetailsSkeleton /> : <GameDetailsContent />}

              <RepacksModal
                visible={showRepacksModal}
                onClose={() => setShowRepacksModal(false)}
              />

              <ConfirmationModal
                visible={hasNSFWContentBlocked}
                onClose={handleNSFWContentRefuse}
                title={t("nsfw_content_title")}
                descriptionText={t("nsfw_content_description", {
                  title: gameTitle,
                })}
                confirmButtonLabel={t("allow_nsfw_content")}
                cancelButtonLabel={t("refuse_nsfw_content")}
                onConfirm={() => setHasNSFWContentBlocked(false)}
                clickOutsideToClose={false}
              />

              {game && (
                <GameOptionsModal
                  visible={showGameOptionsModal}
                  game={game}
                  onClose={() => {
                    setShowGameOptionsModal(false);
                    setGameOptionsInitialCategory("danger_zone");
                  }}
                  initialCategory={gameOptionsInitialCategory}
                  onNavigateHome={() => navigate("/")}
                />
              )}
            </SkeletonTheme>
          );
        }}
      </GameDetailsContextConsumer>
    </GameDetailsContextProvider>
  );
}
