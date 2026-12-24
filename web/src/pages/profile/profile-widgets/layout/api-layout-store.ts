import { bridge } from "@renderer/platform";
import { HydraApiError } from "@renderer/platform/hydra-api";
import { logger } from "@renderer/logger";
import { type LayoutDocument, type LayoutWidget } from "./layout-document";
import {
  LayoutForbiddenError,
  LayoutInvalidError,
  VersionConflictError,
  type LayoutSaveInput,
  type LayoutStore,
} from "./layout-store";
import { takeLayoutTurn } from "./layout-turns";
import { isWidgetType, widgetSpec } from "../registry/widget-registry";
import {
  columns,
  maxWidgets,
  schemaVersion,
  settingsVersionOf,
} from "./layout-rules";
import {
  patchOverviewLayout,
  type WireLayout,
  type WireWidget,
} from "./overview-api";

interface WireResponse {
  version: number;
  highlightColor: string | null;
  layout: WireLayout | null;
}

export const toWireWidget = (widget: LayoutWidget): WireWidget => ({
  id: widget.id,
  type: widget.type,
  pos: { col: widget.pos.col - 1, row: widget.pos.row - 1 },
  size: { w: widget.size.w, h: widget.size.h },
  settingsVersion: settingsVersionOf(widget.type),
  settings: widgetSpec(widget.type).normalizeSettings(widget.settings),
});

const toWireLayout = (layout: LayoutDocument): WireLayout => {
  const limit = maxWidgets();
  if (limit > 0 && layout.widgets.length > limit) {
    throw new LayoutInvalidError(["layout", "widgets"], "too_many_widgets");
  }
  return {
    schemaVersion: schemaVersion(),
    columns: columns(),
    widgets: layout.widgets.map(toWireWidget),
  };
};

export const fromWireLayout = (layout: WireLayout): LayoutDocument => {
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
  return { schemaVersion: 1, columns: 4, widgets };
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

interface WireSaveInput {
  baseVersion: number;
  highlightColor: string;
  layout: WireLayout;
}

export async function saveWireLayout(
  userId: string,
  input: WireSaveInput
): Promise<number> {
  try {
    const response = await bridge.hydraApi.put<WireResponse>(
      "/profile/layout",
      { data: input }
    );
    patchOverviewLayout(userId, {
      version: response.version,
      highlightColor: input.highlightColor,
      layout: response.layout ?? input.layout,
    });
    return response.version;
  } catch (error) {
    throw toStoreError(error);
  }
}

export function createApiLayoutStore(): LayoutStore {
  return {
    async save(userId, input: LayoutSaveInput) {
      const layout = toWireLayout(input.layout);
      const version = await takeLayoutTurn(() =>
        saveWireLayout(userId, { ...input, layout })
      );
      return { ...input, version };
    },
  };
}

export const layoutStore: LayoutStore = createApiLayoutStore();
