import i18n from "i18next";
import { getCurrentUser } from "@renderer/platform";
import { hasActiveSubscription } from "@renderer/platform/session";
import { logger } from "@renderer/logger";
import { toWireWidget } from "../layout/api-layout-store";
import type { PlacedWidget } from "../layout/grid-model";
import type { WidgetSettings, WidgetType } from "../layout/layout-document";
import { isCloudOnly } from "../layout/layout-rules";
import {
  LayoutForbiddenError,
  LayoutInvalidError,
  VersionConflictError,
} from "../layout/layout-store";
import { changeFromOutside, isEditorOpen } from "../layout/layout-turns";
import type { OverviewSection, WireWidget } from "../layout/overview-api";
import { REASON_MESSAGES } from "../layout/use-profile-layout";
import {
  createWidget,
  fitRect,
  hasWidgetSlot,
} from "../layout/widget-placement";
import { isWidgetType, widgetSpec } from "../registry/widget-registry";
import {
  SavedLayoutLoadError,
  changeSavedLayout,
  type SavedLayout,
} from "./saved-layout";
import {
  showSavedLayoutNotice,
  type SavedLayoutNotice,
} from "./saved-layout-toast";

export type AddWidgetStatus =
  | "added"
  | "already-shown"
  | "no-room"
  | "cloud-required"
  | "not-allowed"
  | "editor-open"
  | "conflict"
  | "failed";

export interface AddWidgetResult {
  status: AddWidgetStatus;
  widgetId: string | null;
}

const say = (key: string, options?: Record<string, string>) =>
  i18n.t(key, { ns: "user_profile", ...options });

const toPlaced = ({ id, type, pos, size }: WireWidget): PlacedWidget => ({
  id,
  type,
  col: pos.col + 1,
  row: pos.row + 1,
  w: size.w,
  h: size.h,
});

const shownCollection = (
  widget: WireWidget,
  section: OverviewSection | undefined
) =>
  widget.settings.collectionId ??
  (section?.collection as { id?: string } | null | undefined)?.id;

const findShown = (
  { widgets, sections }: SavedLayout,
  type: WidgetType,
  settings: WidgetSettings
) =>
  widgets.find((widget) => {
    if (widget.type !== type) return false;
    if (widgetSpec(type).singleton) return true;
    return (
      type === "coll" &&
      Boolean(settings.collectionId) &&
      shownCollection(widget, sections[widget.id]) === settings.collectionId
    );
  });

const planAdd =
  (type: WidgetType, settings: WidgetSettings) => (saved: SavedLayout) => {
    const stop = (status: AddWidgetStatus, widgetId: string | null = null) => ({
      widgets: null,
      result: { status, widgetId },
    });
    if (!isWidgetType(type)) return stop("not-allowed");
    const shown = findShown(saved, type, settings);
    if (shown) return stop("already-shown", shown.id);
    if (isCloudOnly(type) && !hasActiveSubscription()) {
      return stop("cloud-required");
    }
    const placed = saved.widgets.map(toPlaced);
    const rect = hasWidgetSlot(placed)
      ? fitRect(placed, widgetSpec(type).sizes, null)
      : null;
    if (!rect) return stop("no-room");
    const widget = createWidget(type, rect);
    return {
      widgets: [
        ...saved.widgets,
        toWireWidget({
          ...widget,
          settings: { ...widget.settings, ...settings },
        }),
      ],
      result: { status: "added" as const, widgetId: widget.id },
    };
  };

const describeFailure = (
  error: unknown,
  fallback: string,
  conflict: string
): { status: AddWidgetStatus; notice: SavedLayoutNotice } => {
  if (error instanceof VersionConflictError) {
    return {
      status: "conflict",
      notice: { text: conflict, problem: "conflict" },
    };
  }
  if (error instanceof LayoutForbiddenError) {
    return {
      status: "not-allowed",
      notice: { text: say("profile_layout_forbidden"), problem: "error" },
    };
  }
  if (error instanceof LayoutInvalidError && REASON_MESSAGES[error.reason]) {
    return {
      status: "not-allowed",
      notice: { text: say(REASON_MESSAGES[error.reason]), problem: "error" },
    };
  }
  logger.error("Failed to change the saved profile layout", error);
  return { status: "failed", notice: { text: fallback, problem: "error" } };
};

async function undoAdd(userId: string, widgetId: string) {
  if (isEditorOpen()) {
    showSavedLayoutNotice({ text: say("widgets_overview_editing") });
    return;
  }
  try {
    await changeFromOutside(() =>
      changeSavedLayout(userId, ({ widgets }) => ({
        widgets: widgets.some(({ id }) => id === widgetId)
          ? widgets.filter(({ id }) => id !== widgetId)
          : null,
        result: null,
      }))
    );
    showSavedLayoutNotice({ text: say("widgets_overview_removed") });
  } catch (error) {
    showSavedLayoutNotice(
      describeFailure(
        error,
        say("widgets_overview_undo_failed"),
        say("widgets_overview_undo_conflict")
      ).notice
    );
  }
}

const noticeFor = (
  userId: string,
  type: WidgetType,
  { status, widgetId }: AddWidgetResult,
  onUndone?: () => void
): SavedLayoutNotice => {
  if (status === "added") {
    return {
      text: say("widgets_overview_added"),
      onUndo:
        widgetId && !isEditorOpen()
          ? () => void undoAdd(userId, widgetId).then(onUndone)
          : undefined,
    };
  }
  if (status === "already-shown") {
    return { text: say("widgets_overview_already") };
  }
  if (status === "no-room") return { text: say("widgets_no_room") };
  if (status === "cloud-required") {
    return {
      text: say("widgets_tile_cloud_title", {
        name: say(`widget_${type}_name`),
      }),
    };
  }
  return { text: say("profile_layout_save_failed"), problem: "error" };
};

async function addToSaved(
  userId: string,
  type: WidgetType,
  settings: WidgetSettings,
  onUndone?: () => void
): Promise<AddWidgetResult> {
  try {
    const result = await changeFromOutside(() =>
      changeSavedLayout<AddWidgetResult>(userId, planAdd(type, settings))
    );
    showSavedLayoutNotice(noticeFor(userId, type, result, onUndone));
    return result;
  } catch (error) {
    if (
      error instanceof LayoutInvalidError &&
      error.reason === "cloud-required"
    ) {
      const result = { status: "cloud-required" as const, widgetId: null };
      showSavedLayoutNotice(noticeFor(userId, type, result));
      return result;
    }
    const { status, notice } = describeFailure(
      error,
      say(
        error instanceof SavedLayoutLoadError
          ? "profile_layout_load_failed"
          : "profile_layout_save_failed"
      ),
      say("widgets_overview_add_conflict")
    );
    showSavedLayoutNotice(notice);
    return { status, widgetId: null };
  }
}

const running = new Map<string, Promise<AddWidgetResult>>();

export function addWidget(
  type: WidgetType,
  settings: WidgetSettings = {},
  onUndone?: () => void
): Promise<AddWidgetResult> {
  const userId = getCurrentUser()?.id;
  if (!userId) {
    return Promise.resolve({ status: "not-allowed", widgetId: null });
  }
  const key = JSON.stringify([userId, type, settings]);
  const current = running.get(key);
  if (current) return current;
  if (isEditorOpen()) {
    showSavedLayoutNotice({ text: say("widgets_overview_editing") });
    return Promise.resolve({ status: "editor-open", widgetId: null });
  }
  const request = addToSaved(userId, type, settings, onUndone).finally(() =>
    running.delete(key)
  );
  running.set(key, request);
  return request;
}
