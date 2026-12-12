import { useTranslation } from "react-i18next";
import {
  SettingsContextConsumer,
  SettingsContextProvider,
} from "@renderer/context";
import { SettingsAccount } from "./settings-account";
import { useFeature, useUserDetails } from "@renderer/hooks";
import { useDocumentTitle } from "@renderer/hooks/use-document-title";
import { Fragment, useMemo } from "react";
import { Navigate, NavLink, useLocation, useParams } from "react-router";
import {
  buildSettingsPath,
  isSettingsCategoryId,
  settingsCategoryFromSlug,
  toAppPath,
} from "@shared";
import { SETTINGS_CATEGORY_STORAGE_KEY } from "@renderer/session-state";
import "./settings.scss";
import {
  BellIcon,
  CloudIcon,
  GearIcon,
  LinkIcon,
  PlayIcon,
  ShieldCheckIcon,
} from "@primer/octicons-react";
import { Camera } from "lucide-react";
import { SettingsContextGeneral } from "./settings-context-general";
import { SettingsContextDownloadSources } from "./settings-context-download-sources";
import { SettingsContextNotifications } from "./settings-context-notifications";
import { SettingsContextContentGameplay } from "./settings-context-content-gameplay";
import { SettingsContextScreenshots } from "./settings-context-screenshots";
import { SettingsContextIntegrations } from "./settings-context-integrations";

/**
 * `/settings` alone, or an unknown category: opens the last category the
 * viewer used. Old `?tab=` links are rewritten first.
 */
function SettingsRedirect() {
  const { pathname, search, hash } = useLocation();
  const currentPath = `${pathname}${search}${hash}`;
  const appPath = toAppPath(currentPath);
  if (appPath !== currentPath) return <Navigate to={appPath} replace />;

  const stored = localStorage.getItem(SETTINGS_CATEGORY_STORAGE_KEY);
  const category = isSettingsCategoryId(stored) ? stored : "general";
  return (
    <Navigate to={`${buildSettingsPath(category)}${search}${hash}`} replace />
  );
}

export default function Settings() {
  const { category } = useParams();

  if (!settingsCategoryFromSlug(category)) return <SettingsRedirect />;

  return <SettingsPage />;
}

function SettingsPage() {
  const { t } = useTranslation("settings");
  useDocumentTitle(t("settings", { ns: "sidebar" }));

  const { userDetails } = useUserDetails();
  const { isFeatureEnabled, Feature } = useFeature();
  const isScreenshotsEnabled = isFeatureEnabled(Feature.Screenshots);

  const categories = useMemo(
    () => [
      {
        id: "general" as const,
        label: t("general"),
        icon: <GearIcon size={16} />,
      },
      {
        id: "download_sources" as const,
        label: t("download_sources"),
        icon: <LinkIcon size={16} />,
      },
      {
        id: "notifications" as const,
        label: t("notifications"),
        icon: <BellIcon size={16} />,
      },
      {
        id: "content_gameplay" as const,
        label: t("content_gameplay"),
        icon: <PlayIcon size={16} />,
      },
      ...(isScreenshotsEnabled
        ? [
            {
              id: "screenshots" as const,
              label: t("screenshots_category"),
              icon: <Camera size={16} />,
            },
          ]
        : []),
      {
        id: "integrations" as const,
        label: t("integrations"),
        icon: <CloudIcon size={16} />,
      },
      ...(userDetails
        ? [
            {
              id: "account_privacy" as const,
              label: `${t("account")} & ${t("privacy")}`,
              icon: <ShieldCheckIcon size={16} />,
            },
          ]
        : []),
    ],
    [t, userDetails, isScreenshotsEnabled]
  );

  return (
    <SettingsContextProvider>
      <SettingsContextConsumer>
        {({ currentCategoryId, appearance }) => {
          const currentCategory =
            categories.find((category) => category.id === currentCategoryId) ??
            categories[0];
          const selectedCategoryId = currentCategory.id;

          const renderCategory = () => {
            if (selectedCategoryId === "general") {
              return <SettingsContextGeneral appearance={appearance} />;
            }

            if (selectedCategoryId === "download_sources") {
              return <SettingsContextDownloadSources />;
            }

            if (selectedCategoryId === "notifications") {
              return <SettingsContextNotifications />;
            }

            if (selectedCategoryId === "content_gameplay") {
              return <SettingsContextContentGameplay />;
            }

            if (selectedCategoryId === "screenshots") {
              return <SettingsContextScreenshots />;
            }

            if (selectedCategoryId === "integrations") {
              return <SettingsContextIntegrations />;
            }

            return <SettingsAccount />;
          };

          return (
            <section className="settings__container">
              <div className="settings__content">
                <nav
                  className="settings__sidebar"
                  aria-label={t("settings", { ns: "sidebar" })}
                >
                  {categories.map((category, index) => {
                    const prevGroup =
                      index > 0
                        ? (categories[index - 1] as { group?: string }).group
                        : undefined;
                    const currentGroup = (category as { group?: string }).group;
                    const showGroupHeader =
                      currentGroup && currentGroup !== prevGroup;

                    return (
                      <Fragment key={category.id}>
                        {showGroupHeader && (
                          <div className="settings__sidebar-group">
                            <div className="settings__sidebar-divider" />
                            <span className="settings__sidebar-group-label">
                              {currentGroup === "classics"
                                ? t("classics_group")
                                : currentGroup}
                            </span>
                          </div>
                        )}
                        {/* The shown category, not the URL, marks the
                            link: an unavailable category falls back to
                            the first one. */}
                        <NavLink
                          data-track="settings_category"
                          to={buildSettingsPath(category.id)}
                          className={() =>
                            `settings__sidebar-button ${
                              currentCategory.id === category.id
                                ? "settings__sidebar-button--active"
                                : ""
                            }`
                          }
                        >
                          <span className="settings__sidebar-button-icon">
                            {category.icon}
                          </span>
                          <span className="settings__sidebar-button-label">
                            {category.label}
                          </span>
                        </NavLink>
                      </Fragment>
                    );
                  })}
                </nav>

                <div className="settings__panel">
                  <h1 className="settings__title">{currentCategory.label}</h1>
                  {renderCategory()}
                </div>
              </div>
            </section>
          );
        }}
      </SettingsContextConsumer>
    </SettingsContextProvider>
  );
}
