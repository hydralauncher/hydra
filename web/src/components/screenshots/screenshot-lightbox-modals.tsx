import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";

import { ConfirmationModal } from "../confirmation-modal/confirmation-modal";
import type { ProfileScreenshot } from "@types";

import { ScreenshotManageModal } from "./screenshot-manage-modal";
import { ScreenshotReportModal } from "./screenshot-report-modal";
import type { ScreenshotCollection } from "./use-screenshot-collection";

interface ScreenshotLightboxModalsProps {
  screenshot: ProfileScreenshot;
  actions: ScreenshotCollection["actions"];
  isDeleteConfirmationVisible: boolean;
  isReportModalVisible: boolean;
  isManageModalVisible: boolean;
  onCloseDeleteConfirmation: () => void;
  onCloseReportModal: () => void;
  onCloseManageModal: () => void;
  onDeleted: () => void;
}

export function ScreenshotLightboxModals({
  screenshot,
  actions,
  isDeleteConfirmationVisible,
  isReportModalVisible,
  isManageModalVisible,
  onCloseDeleteConfirmation,
  onCloseReportModal,
  onCloseManageModal,
  onDeleted,
}: Readonly<ScreenshotLightboxModalsProps>) {
  const { t } = useTranslation("screenshots");

  const handleDeleteConfirm = async () => {
    const wasDeleted = await actions.deleteScreenshot(screenshot);
    if (wasDeleted) onDeleted();
  };

  return (
    <>
      <ConfirmationModal
        visible={isDeleteConfirmationVisible}
        title={t("delete_screenshot_title")}
        descriptionText={t("delete_screenshot_description")}
        confirmButtonLabel={t("delete")}
        cancelButtonLabel={t("cancel")}
        confirmButtonTheme="danger"
        buttonsIsDisabled={actions.deletingIds.has(screenshot.id)}
        onConfirm={() => void handleDeleteConfirm()}
        onClose={onCloseDeleteConfirmation}
      />

      <ScreenshotReportModal
        visible={isReportModalVisible}
        isSubmitting={actions.reportingIds.has(screenshot.id)}
        onClose={onCloseReportModal}
        onSubmit={(values) => actions.reportScreenshot(screenshot, values)}
      />

      <ScreenshotManageModal
        visible={isManageModalVisible}
        screenshot={screenshot}
        isSaving={actions.updatingIds.has(screenshot.id)}
        onClose={onCloseManageModal}
        onSave={(update) => actions.updateScreenshot(screenshot, update)}
      />
    </>
  );
}

export function useLightboxModals(close: () => void) {
  const [isDeleteConfirmationVisible, setIsDeleteConfirmationVisible] =
    useState(false);
  const [isReportModalVisible, setIsReportModalVisible] = useState(false);
  const [isManageModalVisible, setIsManageModalVisible] = useState(false);

  const handleClose = useCallback(() => {
    setIsDeleteConfirmationVisible(false);
    setIsReportModalVisible(false);
    setIsManageModalVisible(false);
    close();
  }, [close]);

  return {
    isDeleteConfirmationVisible,
    isReportModalVisible,
    isManageModalVisible,
    showManageModal: () => setIsManageModalVisible(true),
    hideManageModal: () => setIsManageModalVisible(false),
    showDeleteConfirmation: () => setIsDeleteConfirmationVisible(true),
    hideDeleteConfirmation: () => setIsDeleteConfirmationVisible(false),
    showReportModal: () => setIsReportModalVisible(true),
    hideReportModal: () => setIsReportModalVisible(false),
    handleClose,
  };
}
