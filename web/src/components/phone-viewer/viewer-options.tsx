import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import {
  CopyIcon,
  EyeClosedIcon,
  EyeIcon,
  GearIcon,
  LinkIcon,
  ReportIcon,
  TrashIcon,
  type Icon,
} from "@primer/octicons-react";
import cn from "classnames";

import { InlineEditField } from "../inline-edit-field/inline-edit-field";
import { isScreenshotApproved } from "../screenshots/screenshot-labels";
import type { useLightboxModals } from "../screenshots/screenshot-lightbox-modals";
import type { ScreenshotCollection } from "../screenshots/use-screenshot-collection";
import { useSensitiveScreenshot } from "../screenshots/use-sensitive-screenshot";
import { useDate, useToast, useUserDetails } from "@renderer/hooks";
import { logger } from "@renderer/logger";
import { SouvenirAchievementListItem } from "@renderer/pages/profile/profile-content/souvenir-lightbox";
import { bridge } from "@renderer/platform";
import {
  AuthPage,
  buildProfilePath,
  buildScreenshotSettingsUpdate,
  getPrimarySouvenirAchievement,
  readScreenshotSettings,
  sanitizeScreenshotDescriptionInput,
  SCREENSHOT_DESCRIPTION_MAX_LENGTH,
} from "@shared";
import type { ProfileScreenshot, ProfileSouvenir } from "@types";

import type { PhoneSouvenirControls } from "./viewer-captures";

const visibilityLabels = {
  PUBLIC: "visibility_public",
  FRIENDS: "visibility_friends",
  PRIVATE: "visibility_private",
} as const;

interface OptionRowProps {
  icon: Icon;
  label: ReactNode;
  value?: string;
  isDanger?: boolean;
  isDisabled?: boolean;
  onSelect: () => void;
}

function OptionRow({
  icon: RowIcon,
  label,
  value,
  isDanger = false,
  isDisabled = false,
  onSelect,
}: Readonly<OptionRowProps>) {
  return (
    <button
      type="button"
      className={cn("phone-viewer__option", {
        "phone-viewer__option--danger": isDanger,
      })}
      disabled={isDisabled}
      onClick={onSelect}
    >
      <RowIcon size={20} />
      <span className="phone-viewer__option-label">{label}</span>
      {value && <span className="phone-viewer__option-value">{value}</span>}
    </button>
  );
}

function CopyLinkRow({
  path,
  onDone,
}: Readonly<{ path: string; onDone: () => void }>) {
  const { t } = useTranslation("game_details");
  const { showSuccessToast } = useToast();

  const copy = async () => {
    onDone();
    try {
      await bridge.clipboard.writeText(window.location.origin + path);
      showSuccessToast(t("link_copied"));
    } catch (error) {
      logger.error("Failed to copy the link of a capture", error);
    }
  };

  return (
    <OptionRow
      icon={LinkIcon}
      label={t("copy_link")}
      onSelect={() => void copy()}
    />
  );
}

type ViewerModals = Pick<
  ReturnType<typeof useLightboxModals>,
  "showManageModal" | "showDeleteConfirmation" | "showReportModal"
>;

const closeBefore = (onDone: () => void) => (action: () => void) => () => {
  onDone();
  action();
};

const openReport = (isSignedIn: boolean, showReportModal: () => void) => {
  if (isSignedIn) showReportModal();
  else void bridge.openAuthWindow(AuthPage.SignIn);
};

interface ShotOptionsProps {
  screenshot: ProfileScreenshot;
  actions: ScreenshotCollection["actions"];
  modals: ViewerModals;
  onDone: () => void;
}

export function ShotOptions({
  screenshot,
  actions,
  modals,
  onDone,
}: Readonly<ShotOptionsProps>) {
  const { t } = useTranslation("screenshots");
  const { formatDateTime } = useDate();
  const { userDetails } = useUserDetails();
  const { isHidden } = useSensitiveScreenshot(screenshot);
  const { id, owner, description, visibility, capturedAt } = screenshot;
  const isOwner = userDetails?.id === owner.id;
  const isReported = actions.reportedIds.has(id);
  const hasDescription = Boolean(description);

  const select = closeBefore(onDone);
  const saveDescription = (value: string) => {
    const update = buildScreenshotSettingsUpdate(screenshot, {
      ...readScreenshotSettings(screenshot),
      description: value,
    });
    return (
      Object.keys(update).length === 0 ||
      actions.updateScreenshot(screenshot, update)
    );
  };

  return (
    <>
      {isOwner && (
        <InlineEditField
          key={`${id}:${hasDescription}`}
          className="phone-viewer__description-field"
          label={t(hasDescription ? "edit_description" : "add_description")}
          placeholder={t("add_description")}
          initialValue={description ?? ""}
          allowEmpty={hasDescription}
          maxLength={SCREENSHOT_DESCRIPTION_MAX_LENGTH}
          isSaving={actions.updatingIds.has(id)}
          sanitize={sanitizeScreenshotDescriptionInput}
          onSave={saveDescription}
        />
      )}
      <div className="phone-viewer__about">
        {!isOwner && description && <p>{description}</p>}
        <time dateTime={new Date(capturedAt).toISOString()}>
          {t("captured_on", { date: formatDateTime(capturedAt) })}
        </time>
      </div>
      <CopyLinkRow
        path={buildProfilePath(owner.id, "screenshots", id)}
        onDone={onDone}
      />
      <OptionRow
        icon={CopyIcon}
        label={t("copy_image")}
        isDisabled={
          !screenshot.imageUrl || isHidden || actions.copyingIds.has(id)
        }
        onSelect={select(() => void actions.copyImage(screenshot))}
      />
      {isOwner && (
        <>
          <OptionRow
            icon={GearIcon}
            label={t("manage_screenshot")}
            value={visibility && t(visibilityLabels[visibility])}
            isDisabled={actions.updatingIds.has(id)}
            onSelect={select(modals.showManageModal)}
          />
          <OptionRow
            icon={TrashIcon}
            label={t("delete_screenshot")}
            isDanger
            isDisabled={actions.deletingIds.has(id)}
            onSelect={select(modals.showDeleteConfirmation)}
          />
        </>
      )}
      {!isOwner && isScreenshotApproved(screenshot) && (
        <OptionRow
          icon={ReportIcon}
          label={t(isReported ? "reported" : "report_screenshot")}
          isDisabled={isReported || actions.reportingIds.has(id)}
          onSelect={select(() =>
            openReport(Boolean(userDetails), modals.showReportModal)
          )}
        />
      )}
    </>
  );
}

interface SouvenirOptionsProps {
  souvenir: ProfileSouvenir;
  controls: PhoneSouvenirControls;
  modals: ViewerModals;
  onDone: () => void;
}

export function SouvenirOptions({
  souvenir,
  controls,
  modals,
  onDone,
}: Readonly<SouvenirOptionsProps>) {
  const { t } = useTranslation("user_profile");
  const { formatDateTime } = useDate();
  const achievement = getPrimarySouvenirAchievement(souvenir);
  const { displayName, description, unlockTime } = achievement;
  const others = souvenir.achievements.filter(
    ({ name }) => name.toUpperCase() !== achievement.name.toUpperCase()
  );
  const isPrivate = souvenir.visibility === "PRIVATE";
  const { isReported, isReporting, canLike } = controls;

  const select = closeBefore(onDone);

  return (
    <>
      <div className="phone-viewer__about">
        <h2>{displayName}</h2>
        {description && <p>{description}</p>}
        <time dateTime={new Date(unlockTime).toISOString()}>
          {t("souvenir_unlocked_on", { date: formatDateTime(unlockTime) })}
        </time>
        {others.length > 0 && (
          <>
            <h3>
              {t("souvenir_other_achievements", { count: others.length })}
            </h3>
            <ul>
              {others.map((other) => (
                <SouvenirAchievementListItem
                  key={other.name}
                  achievement={other}
                />
              ))}
            </ul>
          </>
        )}
      </div>
      {controls.ownerId && (
        <CopyLinkRow
          path={buildProfilePath(controls.ownerId, "souvenirs", souvenir.id)}
          onDone={onDone}
        />
      )}
      {controls.isOwner ? (
        <>
          <OptionRow
            icon={isPrivate ? EyeIcon : EyeClosedIcon}
            label={t(
              isPrivate
                ? "show_souvenir_on_profile"
                : "hide_souvenir_from_profile"
            )}
            isDisabled={controls.isUpdatingVisibility}
            onSelect={select(() => controls.onVisibilityChange(souvenir))}
          />
          <OptionRow
            icon={TrashIcon}
            label={t("delete_souvenir")}
            isDanger
            isDisabled={controls.isDeleting}
            onSelect={select(modals.showDeleteConfirmation)}
          />
        </>
      ) : (
        <OptionRow
          icon={ReportIcon}
          label={t(isReported ? "souvenir_reported" : "report_souvenir")}
          isDisabled={isReporting || isReported}
          onSelect={select(() => openReport(canLike, modals.showReportModal))}
        />
      )}
    </>
  );
}
