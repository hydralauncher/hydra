import { bridge } from "@renderer/platform";
import { HydraApiError } from "@renderer/platform/hydra-api";
import { logger } from "@renderer/logger";
import {
  DEFAULT_HIGHLIGHT_COLOR,
  MAX_WIDGETS,
  isHexColor,
  isHighlightStyle,
  isWidgetType,
  type LayoutDocument,
  type LayoutWidget,
  type StoredLayout,
} from "./layout-document";
import {
  LayoutForbiddenError,
  LayoutInvalidError,
  VersionConflictError,
  type LayoutSaveInput,
  type LayoutStore,
} from "./layout-store";
import { widgetSpec } from "../registry/widget-registry";

interface WireWidget {
  id: string;
  type: string;
  pos: { col: number; row: number };
  size: { w: number; h: number };
  settingsVersion: number;
  settings: Record<string, unknown>;
}

interface WireLayout {
  schemaVersion: number;
  columns: number;
  widgets: WireWidget[];
  highlightStyle?: string;
}

interface WireResponse {
  version: number;
  highlightColor: string | null;
  layout: WireLayout | null;
}

const hasGame = (widget: LayoutWidget) =>
  widget.type !== "fav" ||
  (typeof widget.settings.shop === "string" &&
    typeof widget.settings.objectId === "string");

const toWireWidget = (widget: LayoutWidget): WireWidget => ({
  id: widget.id,
  type: widget.type,
  pos: { col: widget.pos.col - 1, row: widget.pos.row - 1 },
  size: { w: widget.size.w, h: widget.size.h },
  settingsVersion: 1,
  settings: widgetSpec(widget.type).normalizeSettings(widget.settings),
});

const toWireLayout = (layout: LayoutDocument): WireLayout => ({
  schemaVersion: 1,
  columns: 4,
  widgets: layout.widgets
    .filter(hasGame)
    .slice(0, MAX_WIDGETS)
    .map(toWireWidget),
  ...(layout.highlightStyle === "flat" ? { highlightStyle: "flat" } : {}),
});

const fromWireLayout = (layout: WireLayout): LayoutDocument => {
  const widgets: LayoutWidget[] = [];
  for (const widget of layout.widgets ?? []) {
    if (!isWidgetType(widget?.type)) {
      logger.warn("profile layout: dropped widget with unknown type", {
        id: widget?.id,
        type: widget?.type,
      });
      continue;
    }
    widgets.push({
      id: widget.id,
      type: widget.type,
      pos: { col: widget.pos.col + 1, row: widget.pos.row + 1 },
      size: { w: widget.size.w, h: widget.size.h },
      settingsVersion: 1,
      settings: widget.settings ?? {},
    });
  }
  return {
    schemaVersion: 1,
    columns: 4,
    widgets,
    highlightStyle: isHighlightStyle(layout.highlightStyle)
      ? layout.highlightStyle
      : "tones",
  };
};

const fromWireResponse = (response: WireResponse): StoredLayout | null => {
  if (!response.layout) return null;
  return {
    version: response.version,
    highlightColor: isHexColor(response.highlightColor)
      ? response.highlightColor
      : DEFAULT_HIGHLIGHT_COLOR,
    layout: fromWireLayout(response.layout),
  };
};

const toStoreError = (error: unknown): unknown => {
  if (!(error instanceof HydraApiError)) return error;
  const data = (error.data ?? {}) as Record<string, unknown>;
  if (error.status === 409) {
    return new VersionConflictError(
      typeof data.currentVersion === "number" ? data.currentVersion : null
    );
  }
  if (error.status === 403) return new LayoutForbiddenError();
  if (error.status === 400 && error.message === "profile/layout-invalid") {
    return new LayoutInvalidError(
      Array.isArray(data.path) ? data.path : [],
      typeof data.reason === "string" ? data.reason : ""
    );
  }
  return error;
};

export function createApiLayoutStore(): LayoutStore {
  return {
    async load(userId) {
      const response = await bridge.hydraApi.get<WireResponse>(
        `/users/${userId}/layout`,
        { needsAuth: false }
      );
      return fromWireResponse(response);
    },
    async save(_userId, input: LayoutSaveInput) {
      try {
        const response = await bridge.hydraApi.put<WireResponse>(
          "/profile/layout",
          {
            data: {
              baseVersion: input.baseVersion,
              highlightColor: input.highlightColor,
              layout: toWireLayout(input.layout),
            },
          }
        );
        return {
          version: response.version,
          highlightColor: input.highlightColor,
          layout: input.layout,
        };
      } catch (error) {
        throw toStoreError(error);
      }
    },
  };
}

export const layoutStore: LayoutStore = createApiLayoutStore();
