import { useContext, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link as RouterLink } from "react-router";
import { ChevronRightIcon } from "@primer/octicons-react";
import cn from "classnames";
import { userProfileContext } from "@renderer/context";
import { buildLibraryPath } from "@shared";
import { CollStack } from "./coll-stack";
import { readCollSettings } from "./coll-settings-model";
import { useProfileCollections } from "./use-profile-collections";
import { WidgetEmpty } from "./widget-empty";
import type { WidgetProps } from "./widget-props";
import "./widget-text.scss";
import "./coll-widget.scss";

const FAN_COVERS = 3;
const GRID_COVERS = 4;

export function CollWidget({
  widgetId,
  settings,
  size,
  isEditing,
}: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  const { isMe } = useContext(userProfileContext);
  const { status, collections, isStale } = useProfileCollections(
    widgetId,
    settings
  );
  const config = readCollSettings(settings);
  const label = t("widget_coll_name");

  if (status === "loading") return null;

  if (status === "failed") {
    return <WidgetEmpty label={label} text={t("widget_coll_unavailable")} />;
  }

  const collection = config.collectionId
    ? collections.find((item) => item.id === config.collectionId)
    : collections[0];

  if (!collection) {
    if (isStale) return null;
    const ownText = config.collectionId
      ? "widget_coll_gone_own"
      : "widget_coll_empty";
    return (
      <WidgetEmpty
        label={label}
        text={t(isMe ? ownText : "widget_coll_empty_visitor")}
      />
    );
  }

  const covers = collection.covers.slice(
    0,
    config.look === "grid" ? GRID_COVERS : FAN_COVERS
  );
  const canOpen = isMe && !isEditing;
  const isWide = size.w >= 2 || size.h === 1;
  const className = cn("coll", `coll--${config.look}`, {
    "coll--wide": isWide,
    "coll--tall": !isWide,
    "coll--open": canOpen,
    "coll--bare": !config.showName,
  });

  const body: ReactNode = (
    <>
      <span className="widget-text__label coll__label">{label}</span>
      <CollStack covers={covers} className="coll__stack" />
      {config.showName && (
        <span className="coll__text">
          <b>{collection.name}</b>
          <span>
            {t("widget_coll_games", { count: collection.gamesCount })}
          </span>
          {canOpen && (
            <em className="coll__go">
              {t("widget_coll_open")}
              <ChevronRightIcon size={14} />
            </em>
          )}
        </span>
      )}
    </>
  );

  if (!canOpen) return <div className={className}>{body}</div>;

  return (
    <RouterLink
      to={buildLibraryPath(collection.id)}
      className={className}
      aria-label={t("widget_coll_open_label", { name: collection.name })}
    >
      {body}
    </RouterLink>
  );
}
