import { useCallback, useEffect, useState } from "react";
import "./theme-editor.scss";
import Editor, { loader } from "@monaco-editor/react";
import type { Theme } from "@types";
import { useParams } from "react-router";
import { Button } from "@renderer/components";
import { CheckIcon } from "@primer/octicons-react";
import { useTranslation } from "react-i18next";
import { MONACO_VS_URL } from "@shared";
import { levelDBService } from "@renderer/services/leveldb.service";

import { bridge } from "@renderer/platform";
import { ipc } from "@renderer/platform/ipc";

loader.config({ paths: { vs: MONACO_VS_URL } });

/**
 * Edits a custom theme's CSS in its own tab. Saving updates every open Hydra
 * tab. The desktop app's achievement notification preview and sounds are gone
 * with the notifications themselves.
 */
export default function ThemeEditor() {
  const [theme, setTheme] = useState<Theme | null>(null);
  const [code, setCode] = useState("");
  const [hasUnsavedChanges, setHasUnsavedChanges] = useState(false);

  const { themeId } = useParams();

  const { t } = useTranslation("settings");

  useEffect(() => {
    window.document.title = "Hydra - Theme Editor";
  }, []);

  useEffect(() => {
    if (!themeId) return;
    levelDBService.get(themeId, "themes").then((loadedTheme) => {
      const theme = loadedTheme as Theme | null;
      if (!theme) return;
      setTheme(theme);
      setCode(theme.code);
    });
  }, [themeId]);

  // Another tab deleted this theme.
  useEffect(
    () =>
      ipc.on("web:close-editor", (closedThemeId: string | null) => {
        if (closedThemeId === null || closedThemeId === themeId) {
          window.close();
        }
      }),
    [themeId]
  );

  const handleSave = useCallback(async () => {
    if (!theme) return;
    await bridge.updateCustomTheme(theme.id, code);
    setHasUnsavedChanges(false);
  }, [code, theme]);

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
        event.preventDefault();
        handleSave();
      }
    };

    window.addEventListener("keydown", handleKeyDown);

    return () => {
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, [handleSave]);

  const handleEditorChange = (value: string | undefined) => {
    if (value !== undefined) {
      setCode(value);
      setHasUnsavedChanges(true);
    }
  };

  return (
    <div className="theme-editor">
      <div className="theme-editor__header">
        <h1>{theme?.name}</h1>
        {hasUnsavedChanges && (
          <div className="theme-editor__header__status"></div>
        )}
      </div>

      <div className="theme-editor__editor">
        <div
          style={{
            position: "absolute",
            top: 0,
            left: 0,
            right: 0,
            bottom: 0,
          }}
        >
          <Editor
            theme="vs-dark"
            defaultLanguage="css"
            value={code}
            onChange={handleEditorChange}
            options={{
              minimap: { enabled: false },
              fontSize: 14,
              lineNumbers: "on",
              wordWrap: "on",
              automaticLayout: true,
            }}
          />
        </div>
      </div>

      <div className="theme-editor__footer">
        <div className="theme-editor__footer-actions">
          <Button onClick={handleSave}>
            <CheckIcon />
            {t("editor_tab_save")}
          </Button>
        </div>
      </div>
    </div>
  );
}
