import { PencilIcon, TrashIcon } from "@primer/octicons-react";
import { buildProfilePath } from "@shared";
import { useTranslation } from "react-i18next";
import { Button } from "@renderer/components/button/button";
import type { Theme } from "@types";
import { Link } from "react-router";
import "./theme-card.scss";
import { useState } from "react";
import { DeleteThemeModal } from "../modals/delete-theme-modal";
import { injectCustomCss, removeCustomCss } from "@renderer/helpers";
import { THEME_WEB_STORE_URL } from "@renderer/constants";
import { levelDBService } from "@renderer/services/leveldb.service";
import { logger } from "@renderer/logger";

import { bridge } from "@renderer/platform";
interface ThemeCardProps {
  theme: Theme;
  onListUpdated: () => void;
}

export const ThemeCard = ({ theme, onListUpdated }: ThemeCardProps) => {
  const { t } = useTranslation("settings");
  const [deleteThemeModalVisible, setDeleteThemeModalVisible] = useState(false);

  const handleSetTheme = async () => {
    try {
      const currentTheme = (await levelDBService.get(
        theme.id,
        "themes"
      )) as Theme | null;

      if (!currentTheme) return;

      const allThemes = (await levelDBService.values("themes")) as {
        id: string;
        isActive?: boolean;
      }[];
      const activeTheme = allThemes.find((t) => t.isActive);

      if (activeTheme) {
        removeCustomCss();
        await bridge.toggleCustomTheme(activeTheme.id, false);
      }

      if (currentTheme.code) {
        injectCustomCss(currentTheme.code);
      }

      await bridge.toggleCustomTheme(currentTheme.id, true);

      onListUpdated();
    } catch (error) {
      logger.error(error);
    }
  };

  const handleUnsetTheme = async () => {
    try {
      removeCustomCss();
      await bridge.toggleCustomTheme(theme.id, false);

      onListUpdated();
    } catch (error) {
      logger.error(error);
    }
  };

  return (
    <>
      <DeleteThemeModal
        visible={deleteThemeModalVisible}
        onClose={() => setDeleteThemeModalVisible(false)}
        onThemeDeleted={onListUpdated}
        themeId={theme.id}
        themeName={theme.name}
        isActive={theme.isActive}
      />

      <div
        className={`theme-card ${theme.isActive ? "theme-card--active" : ""}`}
        key={theme.name}
      >
        <div className="theme-card__header">
          <div className="theme-card__header__title">{theme.name}</div>
        </div>

        {theme.authorName && (
          <p className="theme-card__author">
            {t("by")}

            {theme.author ? (
              <Link
                className="theme-card__author__name"
                to={buildProfilePath(theme.author)}
              >
                {theme.authorName}
              </Link>
            ) : (
              <span className="theme-card__author__name">
                {theme.authorName}
              </span>
            )}
          </p>
        )}

        <div className="theme-card__actions">
          <div className="theme-card__actions__left">
            {theme.isActive ? (
              <Button
                data-track="theme_set"
                onClick={handleUnsetTheme}
                theme="dark"
              >
                {t("unset_theme")}
              </Button>
            ) : (
              <Button
                data-track="theme_set"
                onClick={handleSetTheme}
                theme="outline"
              >
                {t("set_theme")}
              </Button>
            )}
          </div>

          <div className="theme-card__actions__right">
            <Button
              className={
                theme.code.startsWith(THEME_WEB_STORE_URL)
                  ? "theme-card__actions__right--external"
                  : ""
              }
              onClick={() => bridge.openEditorWindow(theme.id)}
              title={t("edit_theme")}
              theme="outline"
            >
              <PencilIcon />
            </Button>

            <Button
              onClick={() => setDeleteThemeModalVisible(true)}
              title={t("delete_theme")}
              theme="outline"
            >
              <TrashIcon />
            </Button>
          </div>
        </div>
      </div>
    </>
  );
};
