import { useContext, useEffect, useRef } from "react";
import type { LayoutWidget } from "../layout/layout-document";
import { settingsVersionOf } from "../layout/layout-rules";
import { widgetSpec } from "../registry/widget-registry";
import { OverviewSeedContext, savedSection } from "./overview-seed";
import {
  isPreviewPending,
  isPreviewSettled,
  isPreviewSupported,
  previewKey,
  previewSection,
  requestPreview,
  usePreviewVersion,
  type PreviewRequest,
} from "./preview-store";
import { useProfileGeneration } from "./use-profile-generation";

const previewRequest = (
  widget: Pick<LayoutWidget, "type" | "size" | "settings">
): PreviewRequest => ({
  type: widget.type,
  size: { w: widget.size.w, h: widget.size.h },
  settingsVersion: settingsVersionOf(widget.type),
  settings: widgetSpec(widget.type).normalizeSettings(widget.settings),
});

export function preloadPreviews(
  ownerId: string,
  widgets: readonly Pick<LayoutWidget, "type" | "size" | "settings">[]
) {
  for (const widget of widgets) {
    requestPreview(
      previewKey(ownerId, widget.type, widget.settings),
      previewRequest(widget)
    );
  }
}

export function usePreviewedWidget(
  widget: LayoutWidget,
  isEditing: boolean
): { shown: LayoutWidget | null; waited: boolean } {
  const value = useContext(OverviewSeedContext);
  const generation = useProfileGeneration();
  const version = usePreviewVersion();
  const ownerId = value?.ownerId;
  const covered =
    savedSection(value, generation, widget.id, widget.settings, widget.type) !==
    null;
  const key =
    ownerId && widgetSpec(widget.type).statsGame && !covered
      ? previewKey(ownerId, widget.type, widget.settings)
      : null;

  useEffect(() => {
    if (key && isEditing) requestPreview(key, previewRequest(widget));
  }, [key, isEditing, widget, version]);

  const loading =
    key !== null &&
    previewSection(key) === null &&
    (isPreviewPending(key) ||
      (isEditing && isPreviewSupported() && !isPreviewSettled(key)));

  const lastShown = useRef<LayoutWidget["settings"] | null>(null);
  const waited = useRef(false);
  if (!loading) lastShown.current = widget.settings;
  else if (!lastShown.current) waited.current = true;

  if (!loading) return { shown: widget, waited: waited.current };
  return {
    shown: lastShown.current
      ? { ...widget, settings: lastShown.current }
      : null,
    waited: waited.current,
  };
}
