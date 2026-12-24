import { getCurrentUser } from "@renderer/platform";
import {
  fromWireLayout,
  saveWireLayout,
  toWireWidget,
} from "../layout/api-layout-store";
import { DEFAULT_HIGHLIGHT_COLOR, isHexColor } from "../layout/layout-document";
import { hasWidgetRule, setLayoutRules } from "../layout/layout-rules";
import {
  LayoutForbiddenError,
  VersionConflictError,
} from "../layout/layout-store";
import {
  reloadOverview,
  type OverviewResponse,
  type OverviewSection,
  type WireWidget,
} from "../layout/overview-api";
import { isWidgetType, parseLayout } from "../registry/widget-registry";

export class SavedLayoutLoadError extends Error {
  constructor() {
    super("layout_load_failed");
  }
}

export interface SavedLayout {
  widgets: readonly WireWidget[];
  sections: Readonly<Record<string, OverviewSection>>;
}

interface LayoutChange<T> {
  widgets: readonly WireWidget[] | null;
  result: T;
}

const currentWidgets = (overview: OverviewResponse): WireWidget[] => {
  const known = parseLayout(fromWireLayout(overview.layout));
  if (!known) throw new SavedLayoutLoadError();
  const newer = overview.layout.widgets.filter(
    ({ type }) => hasWidgetRule(type) && !isWidgetType(type)
  );
  return [...known.widgets.map(toWireWidget), ...newer];
};

async function changeNewest<T>(
  userId: string,
  change: (saved: SavedLayout) => LayoutChange<T>
): Promise<T> {
  const overview = await reloadOverview(userId).catch(() => {
    throw new SavedLayoutLoadError();
  });
  if (getCurrentUser()?.id !== userId) throw new LayoutForbiddenError();
  setLayoutRules(overview.rules);
  const { widgets, result } = change({
    widgets: currentWidgets(overview),
    sections: overview.widgets,
  });
  if (widgets) {
    await saveWireLayout(userId, {
      baseVersion: overview.version,
      highlightColor: isHexColor(overview.highlightColor)
        ? overview.highlightColor
        : DEFAULT_HIGHLIGHT_COLOR,
      layout: { ...overview.layout, widgets: [...widgets] },
    });
  }
  return result;
}

export async function changeSavedLayout<T>(
  userId: string,
  change: (saved: SavedLayout) => LayoutChange<T>
): Promise<T> {
  try {
    return await changeNewest(userId, change);
  } catch (error) {
    if (!(error instanceof VersionConflictError)) throw error;
    return changeNewest(userId, change);
  }
}
