import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import cn from "classnames";
import {
  AlertIcon,
  DownloadIcon,
  FileDirectoryIcon,
  GearIcon,
  InfoIcon,
  LinkExternalIcon,
  SyncIcon,
  TrashIcon,
  XCircleIcon,
} from "@primer/octicons-react";

import {
  Button,
  CheckboxField,
  ConfirmationModal,
  Modal,
  TextField,
} from "@renderer/components";
import { useAppSelector, useToast } from "@renderer/hooks";
import type {
  InstalledProtonTool,
  UserPreferences,
  ProtonFlavor,
  ProtonInstallProgress,
  ProtonInstallSource,
  ProtonManagerState,
  ProtonRelease,
} from "@types";

import "./wine-manager.scss";

/** Same tabs, order and wording as Heroic's Wine Manager on Linux. */
const REPOSITORIES: Array<{ value: ProtonFlavor; type: string }> = [
  { value: "proton-cachyos", type: "Proton-CachyOS" },
  { value: "ge-proton", type: "GE-Proton" },
];

const EXPLANATIONS: Record<ProtonFlavor, { key: string; text: string }> = {
  "proton-cachyos": {
    key: "wine_explanation_proton_cachyos",
    text: "Proton-CachyOS is a Proton variant maintaned by the CachyOS team. It includes extra tools like DXVK-Sarek and D7VK.",
  },
  "ge-proton": {
    key: "wine_explanation_proton_ge",
    text: "GE-Proton is a Proton variant created by Glorious Eggroll. It is meant to be used along with the umu launcher (default in Hydra).",
  },
};

const SOURCE_LABELS: Record<ProtonInstallSource, string> = {
  steam: "Steam",
  compatibility_tools: "Steam compatibilitytools.d",
  heroic: "Heroic",
  hydra: "Hydra",
  system: "System",
  flatpak: "Flatpak",
};

const formatSize = (bytes: number) => {
  if (!bytes) return "-";
  const units = ["B", "KB", "MB", "GB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  return `${value.toFixed(unit >= 2 ? 1 : 0)} ${units[unit]}`;
};

const formatReleaseDate = (date: string, locale: string) =>
  new Date(date).toLocaleDateString(locale, {
    year: "numeric",
    month: "short",
    day: "numeric",
  });

const updateUserPreferences = (values: Partial<UserPreferences>) =>
  window.electron.updateUserPreferences(values);

const progressKey = (flavor: ProtonFlavor, version: string) =>
  `${flavor}:${version}`;

function WineManagerSettingsModal({
  visible,
  state,
  onClose,
  onChanged,
}: Readonly<{
  visible: boolean;
  state: ProtonManagerState | null;
  onClose: () => void;
  onChanged: () => void;
}>) {
  const { t } = useTranslation("wine_manager");
  const steamLocation = state?.locations.find(
    (location) => location.target === "steam"
  );
  const hydraLocation = state?.locations.find(
    (location) => location.target === "hydra"
  );
  const downloadToSteam = state?.installTarget !== "hydra";

  return (
    <Modal
      visible={visible}
      title={t("settings", { defaultValue: "Wine Manager Settings" })}
      onClose={onClose}
    >
      <div className="wine-manager__settings">
        <CheckboxField
          label={t("download_proton_steam", {
            defaultValue: "Download Proton to Steam directory",
          })}
          checked={downloadToSteam}
          onChange={async () => {
            await updateUserPreferences({
              protonInstallTarget: downloadToSteam ? "hydra" : "steam",
            });
            onChanged();
          }}
        />
        <p className="wine-manager__muted">
          {t("download_proton_steam_help", {
            defaultValue:
              "When enabled, Proton will be downloaded directly to the Steam compatibility tools directory instead of Hydra's tools folder, so Steam, Heroic, Lutris and protontricks share the same builds and nothing is downloaded twice.",
          })}
        </p>
        <p className="wine-manager__muted">
          {t("install_location", { defaultValue: "Install location" })}:{" "}
          <code>
            {downloadToSteam ? steamLocation?.path : hydraLocation?.path}
          </code>
        </p>
      </div>
    </Modal>
  );
}

function WineManagerContent() {
  const { t, i18n } = useTranslation("wine_manager");
  const { showErrorToast } = useToast();
  const defaultProtonPath = useAppSelector(
    (state) => state.userPreferences.value?.defaultProtonPath ?? null
  );

  const [repository, setRepository] = useState<ProtonFlavor>("proton-cachyos");
  const [releases, setReleases] = useState<ProtonRelease[]>([]);
  const [refreshing, setRefreshing] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  const [showSettingsModal, setShowSettingsModal] = useState(false);
  const [state, setState] = useState<ProtonManagerState | null>(null);
  const [installed, setInstalled] = useState<InstalledProtonTool[]>([]);
  const [progress, setProgress] = useState<
    Record<string, ProtonInstallProgress>
  >({});
  const [toRemove, setToRemove] = useState<{
    name: string;
    location: string;
    path: string;
  } | null>(null);

  const refreshInstalled = useCallback(async () => {
    const [nextState, nextInstalled] = await Promise.all([
      window.electron.getProtonManagerState(),
      window.electron.listInstalledProtonTools(),
    ]);
    setState(nextState);
    setInstalled(nextInstalled);
  }, []);

  const refreshWineVersions = useCallback(
    async (force = false) => {
      setRefreshing(true);
      setError(null);
      const result = await window.electron.listProtonReleases(
        repository,
        force
      );
      setRefreshing(false);
      if (result.ok) {
        setReleases(result.data);
      } else {
        setError(result.error);
      }
    },
    [repository]
  );

  useEffect(() => {
    void refreshInstalled();
    window.electron
      .getActiveProtonInstalls()
      .then((active) =>
        setProgress(
          Object.fromEntries(
            active.map((item) => [progressKey(item.flavor, item.version), item])
          )
        )
      )
      .catch(() => {
        // No active installs to restore; live progress events still arrive.
      });
  }, [refreshInstalled]);

  useEffect(() => {
    return window.electron.onProtonInstallProgress((item) => {
      setProgress((previous) => ({
        ...previous,
        [progressKey(item.flavor, item.version)]: item,
      }));
      // An install started before this page was (re)opened only reports back
      // through this event, so refresh the lists here when it finishes.
      if (item.stage === "done") {
        void refreshInstalled();
        void refreshWineVersions();
      }
    });
  }, [refreshInstalled, refreshWineVersions]);

  useEffect(() => {
    setReleases([]);
    void refreshWineVersions();
  }, [refreshWineVersions]);

  const refreshAll = async (force = false) => {
    await Promise.all([refreshWineVersions(force), refreshInstalled()]);
  };

  const install = async (release: ProtonRelease) => {
    const result = await window.electron.installProtonRelease(
      release.flavor,
      release.version
    );
    if (result.ok) {
      // The first build installed becomes the default, as in Heroic.
      if (!defaultProtonPath) {
        await updateUserPreferences({ defaultProtonPath: result.data });
      }
    } else if (result.error !== "cancelled") {
      showErrorToast(
        t("install_failed", {
          defaultValue: "Installation of {{version}} failed",
          version: release.version,
        }),
        result.error
      );
    }
    setProgress((previous) => {
      const next = { ...previous };
      delete next[progressKey(release.flavor, release.version)];
      return next;
    });
    await refreshAll();
  };

  const remove = async () => {
    if (!toRemove) return;
    const target = toRemove;
    setToRemove(null);
    const result = await window.electron.removeProtonTool(target.location);
    if (!result.ok) {
      showErrorToast(
        t("remove_failed", { defaultValue: "Could not uninstall" }),
        result.error
      );
      return;
    }
    if (defaultProtonPath === target.path) {
      await updateUserPreferences({ defaultProtonPath: null });
    }
    await refreshAll();
  };

  const filteredReleases = useMemo(() => {
    if (!search) return releases;
    const query = search.toLowerCase();
    return releases.filter((release) =>
      release.version.toLowerCase().includes(query)
    );
  }, [releases, search]);

  const duplicates = installed.filter((tool) => tool.duplicateOf.length > 0);
  const explanation = EXPLANATIONS[repository];

  return (
    <section className="wine-manager">
      <header className="wine-manager__header">
        <div>
          <h1>{t("title", { defaultValue: "Wine Manager" })}</h1>
          <p className="wine-manager__muted">
            {t("subtitle", {
              defaultValue:
                "Download and manage the Proton builds Hydra can use",
            })}
          </p>
        </div>
        <div className="wine-manager__actions">
          <TextField
            value={search}
            theme="dark"
            onChange={(event) => setSearch(event.target.value)}
            placeholder={t("search", { defaultValue: "Search versions..." })}
          />
          <Button
            theme="outline"
            title={t("refresh", { defaultValue: "Refresh" })}
            onClick={() => refreshAll(true)}
          >
            <span
              className={cn({ "wine-manager__spin": refreshing })}
              aria-hidden
            >
              <SyncIcon />
            </span>
          </Button>
          <Button
            theme="outline"
            title={t("settings", { defaultValue: "Settings" })}
            onClick={() => setShowSettingsModal(true)}
          >
            <GearIcon />
          </Button>
        </div>
      </header>

      <div className="wine-manager__tabs" role="tablist">
        {REPOSITORIES.map(({ value, type }) => (
          <button
            key={value}
            type="button"
            role="tab"
            aria-selected={repository === value}
            className={cn("wine-manager__tab", {
              "wine-manager__tab--active": repository === value,
            })}
            onClick={() => {
              setSearch("");
              setRepository(value);
            }}
          >
            {type}
          </button>
        ))}
      </div>

      <div className="wine-manager__alert">
        <InfoIcon />
        <span>{t(explanation.key, { defaultValue: explanation.text })}</span>
      </div>

      <div className="wine-manager__panel">
        <table className="wine-manager__table">
          <thead>
            <tr>
              <th>{t("version", { defaultValue: "Wine version" })}</th>
              <th>{t("release_date", { defaultValue: "Release date" })}</th>
              <th>{t("size", { defaultValue: "Size" })}</th>
              <th className="wine-manager__end">
                {t("action", { defaultValue: "Action" })}
              </th>
            </tr>
          </thead>
          <tbody>
            {filteredReleases.map((release) => {
              const state =
                progress[progressKey(release.flavor, release.version)];
              const isDownloading = state?.stage === "downloading";
              const isUnzipping =
                state?.stage === "extracting" || state?.stage === "verifying";
              const percentage =
                state && state.totalBytes > 0
                  ? (state.downloadedBytes / state.totalBytes) * 100
                  : 0;
              const isInstalled = Boolean(release.installedLocation);
              const isBusy = isDownloading || isUnzipping;
              const isDefault =
                isInstalled && release.installedPath === defaultProtonPath;

              return (
                <tr key={release.version}>
                  <td>
                    <button
                      type="button"
                      className="wine-manager__version"
                      title={t("notes", { defaultValue: "Notes" })}
                      onClick={() =>
                        window.electron.openExternal(release.releaseNotesUrl)
                      }
                    >
                      {release.version}
                      <LinkExternalIcon size={12} />
                    </button>
                    {release.isLatest && (
                      <span className="wine-manager__muted wine-manager__tag">
                        {release.tag}
                      </span>
                    )}
                    {isDefault && (
                      <span className="wine-manager__badge">
                        {t("default", { defaultValue: "Default" })}
                      </span>
                    )}
                  </td>
                  <td className="wine-manager__muted">
                    {formatReleaseDate(release.publishedAt, i18n.language)}
                  </td>
                  <td>
                    {isDownloading || isUnzipping ? (
                      <div className="wine-manager__progress">
                        <span>
                          {isUnzipping
                            ? t("unzipping", { defaultValue: "Unzipping" })
                            : `${percentage.toFixed(1)}%`}
                        </span>
                        <div className="wine-manager__progress-track">
                          <div
                            className={cn("wine-manager__progress-bar", {
                              "wine-manager__progress-bar--indeterminate":
                                isUnzipping,
                            })}
                            style={
                              isUnzipping
                                ? undefined
                                : { width: `${percentage}%` }
                            }
                          />
                        </div>
                      </div>
                    ) : (
                      formatSize(release.size)
                    )}
                  </td>
                  <td className="wine-manager__end">
                    <div className="wine-manager__row-actions">
                      {isBusy && (
                        <Button
                          theme="danger"
                          title={t("abort", { defaultValue: "Abort" })}
                          onClick={() =>
                            window.electron.cancelProtonInstall(
                              release.flavor,
                              release.version
                            )
                          }
                        >
                          <XCircleIcon />
                        </Button>
                      )}
                      {!isBusy && !isInstalled && (
                        <Button
                          theme="outline"
                          title={t("install", { defaultValue: "Install" })}
                          onClick={() => install(release)}
                        >
                          <DownloadIcon />
                        </Button>
                      )}
                      {!isBusy && isInstalled && (
                        <>
                          <Button
                            theme="outline"
                            title={t("open_folder", {
                              defaultValue: "Open folder",
                            })}
                            onClick={() =>
                              window.electron.openProtonFolder(
                                release.installedLocation!
                              )
                            }
                          >
                            <FileDirectoryIcon />
                          </Button>
                          {release.hasUpdate && (
                            <Button
                              theme="outline"
                              title={t("update", { defaultValue: "Update" })}
                              onClick={() => install(release)}
                            >
                              <SyncIcon />
                            </Button>
                          )}
                          <Button
                            theme="danger"
                            title={t("uninstall", {
                              defaultValue: "Uninstall",
                            })}
                            onClick={() =>
                              setToRemove({
                                name: release.version,
                                location: release.installedLocation!,
                                path: release.installedPath!,
                              })
                            }
                          >
                            <TrashIcon />
                          </Button>
                        </>
                      )}
                    </div>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>

        {!refreshing && filteredReleases.length === 0 && (
          <p className="wine-manager__empty">
            {error ??
              (search
                ? t("no_results", {
                    defaultValue: "No Wine versions match your search.",
                  })
                : t("not_found", {
                    defaultValue:
                      "No Wine versions found. Please click the refresh icon to try again.",
                  }))}
          </p>
        )}
      </div>

      <details className="wine-manager__detected">
        <summary>
          {t("detected", {
            defaultValue: "Proton builds detected on this computer ({{count}})",
            count: installed.length,
          })}
          {duplicates.length > 0 && (
            <span className="wine-manager__warning">
              <AlertIcon size={12} />
              {t("duplicates", {
                defaultValue: "{{count}} duplicated",
                count: duplicates.length,
              })}
            </span>
          )}
        </summary>
        <p className="wine-manager__muted">
          {t("detected_help", {
            defaultValue:
              "Hydra reads Proton from Steam, Steam's compatibilitytools.d, Heroic and its own folder. Builds marked as duplicated are the same version installed in more than one place.",
          })}
        </p>
        <ul className="wine-manager__detected-list">
          {installed.map((tool) => (
            <li key={tool.locationPath}>
              <div>
                <strong>{tool.name}</strong>{" "}
                <span className="wine-manager__badge wine-manager__badge--muted">
                  {SOURCE_LABELS[tool.source]}
                </span>
                {tool.path === defaultProtonPath && (
                  <span className="wine-manager__badge">
                    {t("default", { defaultValue: "Default" })}
                  </span>
                )}
                {tool.duplicateOf.length > 0 && (
                  <span
                    className="wine-manager__badge wine-manager__badge--warning"
                    title={tool.duplicateOf.join("\n")}
                  >
                    {t("duplicate", { defaultValue: "Duplicate" })}
                  </span>
                )}
                <div className="wine-manager__muted">
                  <code>{tool.locationPath}</code>
                </div>
              </div>
              <div className="wine-manager__row-actions">
                {tool.path !== defaultProtonPath && (
                  <Button
                    theme="outline"
                    onClick={() =>
                      updateUserPreferences({ defaultProtonPath: tool.path })
                    }
                  >
                    {t("set_default", { defaultValue: "Set as default" })}
                  </Button>
                )}
                <Button
                  theme="outline"
                  title={t("open_folder", { defaultValue: "Open folder" })}
                  onClick={() =>
                    window.electron.openProtonFolder(tool.locationPath)
                  }
                >
                  <FileDirectoryIcon />
                </Button>
                {tool.removable && (
                  <Button
                    theme="danger"
                    title={t("uninstall", { defaultValue: "Uninstall" })}
                    onClick={() =>
                      setToRemove({
                        name: tool.name,
                        location: tool.locationPath,
                        path: tool.path,
                      })
                    }
                  >
                    <TrashIcon />
                  </Button>
                )}
              </div>
            </li>
          ))}
        </ul>
      </details>

      <WineManagerSettingsModal
        visible={showSettingsModal}
        state={state}
        onClose={() => setShowSettingsModal(false)}
        onChanged={refreshInstalled}
      />

      <ConfirmationModal
        visible={toRemove !== null}
        title={t("uninstall_title", {
          defaultValue: "Uninstall {{name}}?",
          name: toRemove?.name ?? "",
        })}
        descriptionText={t("uninstall_description", {
          defaultValue:
            "This permanently deletes {{path}}. Steam, Heroic and other launchers that use this build will no longer see it.",
          path: toRemove?.location ?? "",
        })}
        confirmButtonLabel={t("uninstall", { defaultValue: "Uninstall" })}
        cancelButtonLabel={t("cancel", { defaultValue: "Cancel" })}
        confirmButtonTheme="danger"
        onConfirm={remove}
        onClose={() => setToRemove(null)}
      />
    </section>
  );
}

export default function WineManager() {
  return <WineManagerContent />;
}
