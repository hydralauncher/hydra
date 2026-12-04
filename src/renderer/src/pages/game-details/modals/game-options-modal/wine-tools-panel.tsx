import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router-dom";
import {
  FileDirectoryIcon,
  ListUnorderedIcon,
  SquareFillIcon,
} from "@primer/octicons-react";

import { Button, Modal, TextField } from "@renderer/components";
import { useToast } from "@renderer/hooks";
import type { LibraryGame, ToolResult, WinetricksVerb } from "@types";

import "./wine-tools-panel.scss";

interface WineToolsPanelProps {
  game: LibraryGame;
}

const lineClass = (line: string) => {
  const lower = line.toLowerCase();
  if (lower.includes(" err") || lower.startsWith("err")) return "error";
  if (lower.includes(" warn") || lower.includes("not installed!"))
    return "warning";
  return "info";
};

/** Port of Heroic's Winetricks dialog (components/UI/Winetricks). */
function WinetricksDialog({
  game,
  onClose,
}: Readonly<{ game: LibraryGame; onClose: () => void }>) {
  const { t } = useTranslation("game_details");
  const [loading, setLoading] = useState(true);
  const [installed, setInstalled] = useState<string[]>([]);
  const [allComponents, setAllComponents] = useState<WinetricksVerb[]>([]);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  const [installing, setInstalling] = useState(false);
  const [installingComponent, setInstallingComponent] = useState("");
  const [guiOpen, setGuiOpen] = useState(false);
  const [logs, setLogs] = useState<string[]>([]);
  const logRef = useRef<HTMLDivElement>(null);
  const autoScroll = useRef(true);

  const loadCatalog = async () => {
    setLoading(true);
    const result = await window.electron.getGameWinetricksCatalog(
      game.shop,
      game.objectId
    );
    if (result.ok) {
      setInstalled(result.data.installed);
      setAllComponents(result.data.verbs);
      setLoadError(null);
    } else {
      setLoadError(result.error);
    }
    setLoading(false);
  };

  useEffect(() => {
    void loadCatalog();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    return window.electron.onCompatLog((entry) => {
      if (entry.gameId !== game.objectId) return;
      if (!["winetricks", "umu", "wine-tools"].includes(entry.source)) return;
      setLogs((current) => [...current.slice(-100), entry.message]);
    });
  }, [game.objectId]);

  useEffect(() => {
    if (autoScroll.current && logRef.current) {
      logRef.current.scrollTop = logRef.current.scrollHeight;
    }
  }, [logs]);

  const searchResults = useMemo(() => {
    if (search.length < 2) return [];
    const query = search.toLowerCase();
    const rank = (name: string) => {
      if (name.startsWith(query)) return 0;
      if (name.includes(query)) return 1;
      return 2;
    };
    return allComponents
      .filter(
        (component) =>
          (component.name.includes(query) ||
            component.description.toLowerCase().includes(query)) &&
          !installed.includes(component.name)
      )
      .sort(
        (a, b) => rank(a.name) - rank(b.name) || a.name.localeCompare(b.name)
      );
  }, [search, allComponents, installed]);

  const install = async (component: string) => {
    setSearch("");
    setInstalling(true);
    setInstallingComponent(component);
    const result = await window.electron.installGameWinetricksVerbs(
      game.shop,
      game.objectId,
      [component]
    );
    setLogs((current) => [...current, result.ok ? "Done" : result.error]);
    setInstalling(false);
    setInstallingComponent("");
    await loadCatalog();
  };

  const launchWinetricks = async () => {
    setGuiOpen(true);
    const result = await window.electron.openGameWinetricksGui(
      game.shop,
      game.objectId
    );
    if (!result.ok) setLogs((current) => [...current, result.error]);
    setGuiOpen(false);
    await loadCatalog();
  };

  const busy = guiOpen || installing || loading;

  return (
    <Modal visible title="Winetricks" onClose={onClose} large>
      <div className="winetricks-dialog">
        {!loading && (
          <div className="winetricks-dialog__install">
            {!installing && allComponents.length !== 0 && (
              <div className="winetricks-dialog__actions">
                <div className="winetricks-dialog__search">
                  <TextField
                    value={search}
                    theme="dark"
                    onChange={(event) => setSearch(event.target.value)}
                    placeholder={t("winetricks_search", {
                      defaultValue: "Search fonts or components",
                    })}
                  />
                  {searchResults.length > 0 && (
                    <ul className="winetricks-dialog__suggestions">
                      {searchResults.map((component) => (
                        <li key={`${component.category}-${component.name}`}>
                          <span>
                            <strong>{component.name}</strong>
                            <small>{component.description}</small>
                          </span>
                          <Button onClick={() => install(component.name)}>
                            {t("winetricks_install", {
                              defaultValue: "Install",
                            })}
                          </Button>
                        </li>
                      ))}
                    </ul>
                  )}
                </div>
                <Button
                  theme="outline"
                  disabled={busy}
                  onClick={launchWinetricks}
                >
                  {t("winetricks_open_gui", {
                    defaultValue: "Open winetricks GUI",
                  })}
                </Button>
              </div>
            )}
            {allComponents.length === 0 && (
              <span>
                {loadError ??
                  t("winetricks_no_components", {
                    defaultValue: "No available components",
                  })}
              </span>
            )}
            {installing && (
              <p>
                {t("winetricks_installing", {
                  defaultValue: "Installation in progress: {{component}}",
                  component: installingComponent,
                })}
              </p>
            )}
          </div>
        )}

        <div className="winetricks-dialog__installed">
          <b>
            {t("winetricks_installed", {
              defaultValue: "Installed components:",
            })}
          </b>{" "}
          {loading && (
            <span>
              {t("winetricks_loading", {
                defaultValue:
                  "Loading available components ... (the first time this downloads winetricks and may create the prefix)",
              })}
            </span>
          )}
          {!loading && installed.length === 0 && (
            <span>
              {t("winetricks_nothing_yet", {
                defaultValue: "Nothing was installed by winetricks yet",
              })}
            </span>
          )}
          {!loading && <span>{installed.join(", ")}</span>}
        </div>

        <div className="winetricks-dialog__progress-header">
          {t("winetricks_progress", { defaultValue: "Progress" })}:
        </div>
        {busy && <div className="winetricks-dialog__bar" />}
        <div
          ref={logRef}
          className="winetricks-dialog__log"
          onScroll={(event) => {
            const target = event.currentTarget;
            autoScroll.current =
              target.scrollTop + target.clientHeight >= target.scrollHeight - 4;
          }}
        >
          {logs.map((line, index) => (
            <p
              // eslint-disable-next-line react/no-array-index-key
              key={index}
              className={`winetricks-dialog__log-line winetricks-dialog__log-line--${lineClass(line)}`}
            >
              {line}
            </p>
          ))}
        </div>
      </div>
    </Modal>
  );
}

function ToolRow({
  label,
  description,
  children,
}: Readonly<{
  label: string;
  description: string;
  children: React.ReactNode;
}>) {
  return (
    <div className="wine-tools-panel__row">
      <div>
        <div className="wine-tools-panel__label">{label}</div>
        <div className="wine-tools-panel__description">{description}</div>
      </div>
      {children}
    </div>
  );
}

/** Port of Heroic's game settings "Tools" section. */
export function WineToolsPanel({ game }: Readonly<WineToolsPanelProps>) {
  const { t } = useTranslation("game_details");
  const navigate = useNavigate();
  const { showSuccessToast, showErrorToast } = useToast();
  const [winecfgRunning, setWinecfgRunning] = useState(false);
  const [winetricksRunning, setWinetricksRunning] = useState(false);
  const [runExeRunning, setRunExeRunning] = useState(false);

  const report = (result: ToolResult<void>, success?: string) => {
    if (!result.ok) showErrorToast(result.error);
    else if (success) showSuccessToast(success);
  };

  const runWinecfg = async () => {
    setWinecfgRunning(true);
    report(await window.electron.runGameWinecfg(game.shop, game.objectId));
    setWinecfgRunning(false);
  };

  const handleRunExe = async () => {
    const { filePaths } = await window.electron.showOpenDialog({
      title: t("runexe_title", { defaultValue: "Select EXE to run" }),
      properties: ["openFile"],
      defaultPath: game.executablePath ?? undefined,
    });
    if (!filePaths.length) return;
    setRunExeRunning(true);
    report(
      await window.electron.runExecutableInGamePrefix(
        game.shop,
        game.objectId,
        filePaths[0]
      )
    );
    setRunExeRunning(false);
  };

  const running = t("tools_running", { defaultValue: "Running..." });
  const open = t("tools_open", { defaultValue: "Open" });
  const gameLogFile = `umu-${game.objectId.replaceAll(/[^\w.-]/g, "_")}.log`;

  return (
    <div className="wine-tools-panel">
      {winetricksRunning && (
        <WinetricksDialog
          game={game}
          onClose={() => setWinetricksRunning(false)}
        />
      )}

      <ToolRow
        label="Winecfg"
        description={t("winecfg_description", {
          defaultValue: "Open the Wine configuration panel for this prefix",
        })}
      >
        <Button theme="outline" disabled={winecfgRunning} onClick={runWinecfg}>
          {winecfgRunning ? running : open}
        </Button>
      </ToolRow>

      <ToolRow
        label="Winetricks"
        description={t("winetricks_description", {
          defaultValue:
            "Install windows libraries and components into this prefix",
        })}
      >
        <Button theme="outline" onClick={() => setWinetricksRunning(true)}>
          {open}
        </Button>
      </ToolRow>

      <ToolRow
        label={t("runexe_label", { defaultValue: "Run EXE on Prefix" })}
        description={t("runexe_description", {
          defaultValue:
            "Run any executable inside this prefix, such as an installer",
        })}
      >
        <Button theme="outline" disabled={runExeRunning} onClick={handleRunExe}>
          {runExeRunning
            ? running
            : t("tools_select_exe", { defaultValue: "Select EXE" })}
        </Button>
      </ToolRow>

      <div className="wine-tools-panel__extras">
        <Button
          theme="outline"
          onClick={async () =>
            report(
              await window.electron.openGameWinePrefixFolder(
                game.shop,
                game.objectId
              )
            )
          }
        >
          <FileDirectoryIcon />
          {t("open_prefix_folder", { defaultValue: "Open prefix" })}
        </Button>
        <Button
          theme="outline"
          onClick={async () =>
            report(
              await window.electron.killGameWineserver(
                game.shop,
                game.objectId
              ),
              t("wineserver_killed", {
                defaultValue: "Stopped all Wine processes in this prefix",
              })
            )
          }
        >
          <SquareFillIcon />
          {t("kill_wine_processes", { defaultValue: "Stop Wine processes" })}
        </Button>
        <Button
          theme="outline"
          onClick={() =>
            navigate(
              `/settings?tab=logs&log=${encodeURIComponent(gameLogFile)}`
            )
          }
        >
          <ListUnorderedIcon />
          {t("view_game_log", { defaultValue: "Game log" })}
        </Button>
      </div>
    </div>
  );
}
