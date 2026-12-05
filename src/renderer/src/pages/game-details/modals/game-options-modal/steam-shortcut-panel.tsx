import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { AlertIcon, CheckIcon } from "@primer/octicons-react";

import { Button } from "@renderer/components";
import { useToast } from "@renderer/hooks";
import type { LibraryGame, SteamShortcutLinuxStatus } from "@types";

import "./steam-shortcut-panel.scss";

/**
 * Linux only: shows whether the game's Steam shortcut starts Hydra (like
 * Heroic) and updates shortcuts made before that, which start the .exe.
 */
export function SteamShortcutPanel({ game }: Readonly<{ game: LibraryGame }>) {
  const { t } = useTranslation("game_details");
  const { showSuccessToast, showErrorToast } = useToast();
  const [status, setStatus] = useState<SteamShortcutLinuxStatus | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    try {
      setStatus(
        await window.electron.getSteamShortcutLinuxStatus(
          game.shop,
          game.objectId
        )
      );
    } catch {
      setStatus(null);
    }
  }, [game.shop, game.objectId]);

  useEffect(() => {
    void load();
  }, [load, game.steamShortcutAppId]);

  if (!status?.exists) return null;

  const convert = async () => {
    setBusy(true);
    try {
      await window.electron.convertSteamShortcutToHydra(
        game.shop,
        game.objectId
      );
      showSuccessToast(
        t("steam_shortcut_updated", {
          defaultValue: "Steam shortcut updated",
        }),
        t("you_might_need_to_restart_steam")
      );
    } catch (error) {
      showErrorToast(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
    await load();
  };

  return (
    <div className="game-options-modal__section steam-shortcut-panel">
      <div className="game-options-modal__header">
        <h2>{t("steam_shortcut_linux_title", { defaultValue: "Steam" })}</h2>
        <h4 className="game-options-modal__header-description">
          {t("steam_shortcut_linux_description", {
            defaultValue:
              "Steam shortcuts start the game through Hydra, so Steam and Hydra use the same Wine prefix, Proton build and saves.",
          })}
        </h4>
      </div>

      {status.launchesThroughHydra ? (
        <p className="steam-shortcut-panel__ok">
          <CheckIcon />
          {t("steam_shortcut_through_hydra", {
            defaultValue:
              "The Steam shortcut starts the game through Hydra. Both use the same prefix.",
          })}
        </p>
      ) : (
        <div className="steam-shortcut-panel__notice">
          <AlertIcon />
          <div>
            <p>
              {t("steam_shortcut_direct_exe", {
                defaultValue:
                  "The Steam shortcut starts the game's .exe directly, so Steam runs it in its own Wine prefix with separate saves.",
              })}
            </p>
            <Button theme="outline" disabled={busy} onClick={convert}>
              {t("steam_shortcut_convert", {
                defaultValue: "Start through Hydra",
              })}
            </Button>
          </div>
        </div>
      )}

      {status.forcedCompatTool && status.launchesThroughHydra && (
        <div className="steam-shortcut-panel__notice">
          <AlertIcon />
          <div>
            <p>
              {status.steamRunning
                ? t("steam_shortcut_forced_tool_running", {
                    defaultValue:
                      'Steam is set to run this shortcut with "{{tool}}". In Steam, open the shortcut\'s Properties → Compatibility and turn off "Force the use of a specific Steam Play compatibility tool", or close Steam and update the shortcut here again.',
                    tool: status.forcedCompatTool,
                  })
                : t("steam_shortcut_forced_tool", {
                    defaultValue:
                      'Steam is set to run this shortcut with "{{tool}}". Update the shortcut again to turn that off.',
                    tool: status.forcedCompatTool,
                  })}
            </p>
            {!status.steamRunning && (
              <Button theme="outline" disabled={busy} onClick={convert}>
                {t("steam_shortcut_convert_again", {
                  defaultValue: "Update shortcut",
                })}
              </Button>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
