import {
  Avatar,
  Button,
  CheckboxField,
  ConfirmationModal,
  SelectField,
} from "@renderer/components";
import { Controller, useForm } from "react-hook-form";
import { useTranslation } from "react-i18next";
import { useDate, useFeature, useToast, useUserDetails } from "@renderer/hooks";
import { useCallback, useContext, useEffect, useState } from "react";
import {
  CloudIcon,
  KeyIcon,
  MailIcon,
  ShieldCheckIcon,
  XCircleFillIcon,
} from "@primer/octicons-react";
import { settingsContext } from "@renderer/context";
import { AuthPage } from "@shared";
import "./settings-account.scss";
import "./settings-general.scss";
import { logger } from "@renderer/logger";
import type {
  ProfileVisibility,
  ScreenshotCommentsPolicy,
  UpdateProfileRequest,
} from "@types";

import { bridge } from "@renderer/platform";
interface FormValues {
  profileVisibility: ProfileVisibility;
  allowCloudGifts: boolean;
  souvenirsVisibility: ProfileVisibility;
}

const SCREENSHOT_COMMENTS_POLICIES: ScreenshotCommentsPolicy[] = [
  "EVERYONE",
  "FRIENDS",
  "NOBODY",
];

interface ScreenshotPrivacySettingsProps {
  visibilityOptions: { value: string; label: string }[];
  showCommentsPolicy: boolean;
}

function ScreenshotPrivacySettings({
  visibilityOptions,
  showCommentsPolicy,
}: Readonly<ScreenshotPrivacySettingsProps>) {
  const { t } = useTranslation("settings");
  const { t: tScreenshots } = useTranslation("screenshots");
  const { userDetails, patchUser } = useUserDetails();
  const { showSuccessToast, showErrorToast } = useToast();
  const [isSaving, setIsSaving] = useState(false);
  const screenshotsVisibility = userDetails?.screenshotsVisibility;
  const screenshotCommentsPolicy = userDetails?.screenshotCommentsPolicy;

  const saveChange = async (update: UpdateProfileRequest) => {
    setIsSaving(true);
    try {
      await patchUser(update);
      showSuccessToast(t("changes_saved"));
    } catch (error) {
      logger.error("Failed to update screenshot privacy", error);
      showErrorToast(tScreenshots("update_failed"));
    } finally {
      setIsSaving(false);
    }
  };

  return (
    <>
      {screenshotsVisibility ? (
        <section className="settings-account__section">
          <SelectField
            label={tScreenshots("privacy_screenshots_visibility")}
            value={screenshotsVisibility}
            onChange={(event) =>
              void saveChange({
                screenshotsVisibility: event.target.value as ProfileVisibility,
              })
            }
            options={visibilityOptions.map((visibility) => ({
              key: visibility.value,
              value: visibility.value,
              label: visibility.label,
            }))}
            disabled={isSaving}
          />
        </section>
      ) : null}

      {showCommentsPolicy && screenshotCommentsPolicy ? (
        <section className="settings-account__section">
          <SelectField
            label={tScreenshots("privacy_screenshot_comments_policy")}
            value={screenshotCommentsPolicy}
            onChange={(event) =>
              void saveChange({
                screenshotCommentsPolicy: event.target
                  .value as ScreenshotCommentsPolicy,
              })
            }
            options={SCREENSHOT_COMMENTS_POLICIES.map((policy) => ({
              key: policy,
              value: policy,
              label: tScreenshots(`comments_policy_${policy.toLowerCase()}`),
            }))}
            disabled={isSaving}
          />
        </section>
      ) : null}
    </>
  );
}

function AdultGamesSettings() {
  const { t } = useTranslation("settings");
  const { t: tScreenshots } = useTranslation("screenshots");
  const { userDetails, patchUser } = useUserDetails();
  const { showSuccessToast, showErrorToast } = useToast();
  const [isSaving, setIsSaving] = useState(false);
  const [isConfirming, setIsConfirming] = useState(false);
  const showAdultGames = userDetails?.showAdultGames;

  const saveChange = async (update: UpdateProfileRequest) => {
    setIsSaving(true);
    try {
      await patchUser(update);
      setIsConfirming(false);
      showSuccessToast(t("changes_saved"));
    } catch (error) {
      logger.error("Failed to update 18+ games setting", error);
      showErrorToast(tScreenshots("update_failed"));
    } finally {
      setIsSaving(false);
    }
  };

  if (showAdultGames === undefined) return null;

  return (
    <section className="settings-account__section">
      <h3>{t("adult_games")}</h3>
      <CheckboxField
        checked={showAdultGames}
        disabled={isSaving}
        label={
          <span className="settings-general__hinted-label">
            {t("show_adult_games")}
            <small>{t("show_adult_games_hint")}</small>
          </span>
        }
        onChange={(event) => {
          if (event.target.checked) {
            setIsConfirming(true);
          } else {
            void saveChange({ showAdultGames: false });
          }
        }}
      />

      <ConfirmationModal
        visible={isConfirming}
        title={t("adult_games_confirm_title")}
        descriptionText={t("adult_games_confirm_description")}
        confirmButtonLabel={t("adult_games_confirm")}
        cancelButtonLabel={t("cancel")}
        buttonsIsDisabled={isSaving}
        clickOutsideToClose={!isSaving}
        trapFocus
        onConfirm={() => void saveChange({ showAdultGames: true })}
        onClose={() => setIsConfirming(false)}
      />
    </section>
  );
}

export function SettingsAccount() {
  const { t } = useTranslation("settings");
  const { isFeatureEnabled, Feature } = useFeature();
  const isScreenshotsEnabled = isFeatureEnabled(Feature.Screenshots);

  const [isUnblocking, setIsUnblocking] = useState(false);

  const { showSuccessToast } = useToast();

  const { blockedUsers, fetchBlockedUsers } = useContext(settingsContext);

  const { formatDate } = useDate();

  const {
    control,
    formState: { isSubmitting },
    setValue,
    handleSubmit,
  } = useForm<FormValues>({
    defaultValues: {
      profileVisibility: "PUBLIC",
      souvenirsVisibility: "PRIVATE",
    },
  });

  const {
    userDetails,
    hasActiveSubscription,
    patchUser,
    fetchUserDetails,
    updateUserDetails,
    unblockUser,
  } = useUserDetails();

  useEffect(() => {
    if (userDetails?.profileVisibility) {
      setValue("profileVisibility", userDetails.profileVisibility);
      setValue("allowCloudGifts", userDetails.allowCloudGifts);
    }
    if (userDetails?.souvenirsVisibility) {
      setValue("souvenirsVisibility", userDetails.souvenirsVisibility);
    }
  }, [userDetails, setValue]);

  useEffect(() => {
    const unsubscribe = bridge.onAccountUpdated(() => {
      fetchUserDetails().then((response) => {
        if (response) {
          updateUserDetails(response);
        }
      });
      showSuccessToast(t("account_data_updated_successfully"));
    });

    return () => {
      unsubscribe();
    };
  }, [fetchUserDetails, updateUserDetails, t, showSuccessToast]);

  const visibilityOptions = [
    { value: "PUBLIC", label: t("public") },
    { value: "FRIENDS", label: t("friends_only") },
    { value: "PRIVATE", label: t("private") },
  ];

  const onSubmit = async (values: FormValues) => {
    await patchUser(values);
    showSuccessToast(t("changes_saved"));
  };

  const handleUnblockClick = useCallback(
    (id: string) => {
      setIsUnblocking(true);

      unblockUser(id)
        .then(() => {
          fetchBlockedUsers();
          showSuccessToast(t("user_unblocked"));
        })
        .finally(() => {
          setIsUnblocking(false);
        });
    },
    [unblockUser, fetchBlockedUsers, t, showSuccessToast]
  );

  const getHydraCloudSectionContent = () => {
    const hasSubscribedBefore = Boolean(userDetails?.subscription?.expiresAt);
    const isRenewalActive = userDetails?.subscription?.status === "active";

    if (!hasSubscribedBefore) {
      return {
        description: <small>{t("no_subscription")}</small>,
        callToAction: t("become_subscriber"),
      };
    }

    if (hasActiveSubscription) {
      return {
        description: isRenewalActive ? (
          <>
            <small>
              {t("subscription_renews_on", {
                date: formatDate(userDetails.subscription!.expiresAt!),
              })}
            </small>
            <small>{t("bill_sent_until")}</small>
          </>
        ) : (
          <>
            <small>{t("subscription_renew_cancelled")}</small>
            <small>
              {t("subscription_active_until", {
                date: formatDate(userDetails!.subscription!.expiresAt!),
              })}
            </small>
          </>
        ),
        callToAction: t("manage_subscription"),
      };
    }

    return {
      description: (
        <small>
          {t("subscription_expired_at", {
            date: formatDate(userDetails!.subscription!.expiresAt!),
          })}
        </small>
      ),
      callToAction: t("renew_subscription"),
    };
  };

  if (!userDetails) return null;

  return (
    <form className="settings-account__form" onSubmit={handleSubmit(onSubmit)}>
      <Controller
        control={control}
        name="profileVisibility"
        render={({ field }) => {
          const handleChange = (
            event: React.ChangeEvent<HTMLSelectElement>
          ) => {
            field.onChange(event);
            handleSubmit(onSubmit)();
          };

          return (
            <section className="settings-account__section">
              <SelectField
                label={t("profile_visibility")}
                value={field.value}
                onChange={handleChange}
                options={visibilityOptions.map((visiblity) => ({
                  key: visiblity.value,
                  value: visiblity.value,
                  label: visiblity.label,
                }))}
                disabled={isSubmitting}
              />
            </section>
          );
        }}
      />

      <Controller
        control={control}
        name="souvenirsVisibility"
        render={({ field }) => {
          const handleChange = (
            event: React.ChangeEvent<HTMLSelectElement>
          ) => {
            field.onChange(event);
            handleSubmit(onSubmit)();
          };

          return (
            <section className="settings-account__section">
              <SelectField
                label={t("souvenirs_visibility")}
                value={field.value}
                onChange={handleChange}
                options={visibilityOptions.map((visibility) => ({
                  key: visibility.value,
                  value: visibility.value,
                  label: visibility.label,
                }))}
                disabled={isSubmitting}
              />
            </section>
          );
        }}
      />

      {isScreenshotsEnabled ? (
        <ScreenshotPrivacySettings
          visibilityOptions={visibilityOptions}
          showCommentsPolicy={isFeatureEnabled(Feature.ScreenshotComments)}
        />
      ) : null}

      <section className="settings-account__section">
        <h4>{t("current_username")}</h4>
        <p>{userDetails?.username}</p>

        <h4>{t("current_email")}</h4>
        <p>{userDetails?.email ?? t("no_email_account")}</p>

        <div className="settings-account__actions">
          <Button
            theme="outline"
            onClick={() => bridge.openAuthWindow(AuthPage.UpdateEmail)}
          >
            <MailIcon />
            {t("update_email")}
          </Button>

          <Button
            theme="outline"
            onClick={() => bridge.openAuthWindow(AuthPage.UpdatePassword)}
          >
            <KeyIcon />
            {t("update_password")}
          </Button>
        </div>
      </section>

      {userDetails.twoFactor !== undefined ? (
        <section className="settings-account__section">
          <h3>{t("two_factor_title")}</h3>
          <div className="settings-account__subscription-info">
            <small>
              {userDetails.twoFactor
                ? t("two_factor_on_since", {
                    date: formatDate(userDetails.twoFactor.enabledAt),
                    count: userDetails.twoFactor.recoveryCodesLeft,
                  })
                : t("two_factor_off")}
            </small>
          </div>

          <Button
            className="settings-account__subscription-button"
            theme="outline"
            onClick={() =>
              bridge.openAuthWindow(
                userDetails.twoFactor
                  ? AuthPage.TwoFactor
                  : AuthPage.TwoFactorSetup
              )
            }
          >
            <ShieldCheckIcon />
            {userDetails.twoFactor
              ? t("two_factor_manage")
              : t("two_factor_set_up")}
          </Button>
        </section>
      ) : null}

      <section className="settings-account__section">
        <h3>{t("hydra_cloud")}</h3>
        <div className="settings-account__subscription-info">
          {getHydraCloudSectionContent().description}
        </div>

        <Button
          data-track="cloud_checkout"
          className="settings-account__subscription-button"
          theme="outline"
          onClick={() => bridge.openCheckout()}
        >
          <CloudIcon />
          {getHydraCloudSectionContent().callToAction}
        </Button>
      </section>

      <Controller
        control={control}
        name="allowCloudGifts"
        render={({ field }) => (
          <section className="settings-account__section">
            <h3>{t("cloud_gifts")}</h3>
            <CheckboxField
              checked={field.value ?? true}
              disabled={isSubmitting}
              label={t("allow_cloud_gifts")}
              onChange={(event) => {
                field.onChange(event.target.checked);
                void handleSubmit(onSubmit)();
              }}
            />
          </section>
        )}
      />

      <AdultGamesSettings />

      <section className="settings-account__section">
        <h3>{t("blocked_users")}</h3>

        {blockedUsers.length > 0 ? (
          <ul className="settings-account__blocked-users">
            {blockedUsers.map((user) => {
              return (
                <li key={user.id} className="settings-account__blocked-user">
                  <div className="settings-account__user-info">
                    <Avatar
                      className="settings-account__user-avatar"
                      size={32}
                      src={user.profileImageUrl}
                      alt={user.displayName}
                    />
                    <span>{user.displayName}</span>
                  </div>

                  <button
                    type="button"
                    className="settings-account__unblock-button"
                    onClick={() => handleUnblockClick(user.id)}
                    disabled={isUnblocking}
                  >
                    <XCircleFillIcon />
                  </button>
                </li>
              );
            })}
          </ul>
        ) : (
          <small>{t("no_users_blocked")}</small>
        )}
      </section>
    </form>
  );
}
