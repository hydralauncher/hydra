import type { CSSProperties } from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import type { WidgetProps } from "../widget-props";
import { readAchievements, readAchView } from "./cuphead-data";
import { CupImg } from "./cuphead-parts";
import { CupCard } from "./cuphead-sheet";
import type { CupheadEarned } from "./cuphead-types";
import {
  CupheadWidget,
  useCupheadSeen,
  type CupheadView,
} from "./cuphead-widget";
import "./cuphead-ach.scss";

const NEWEST_COUNT = 3;

const newestOf = (earned: readonly CupheadEarned[]) =>
  [...earned].sort((a, b) => (b.earnedAtMs ?? 0) - (a.earnedAtMs ?? 0));

function Medal({
  view,
  id,
  className,
}: Readonly<{ view: CupheadView; id: string; className?: string }>) {
  const { art, text } = view;
  if (!art.item(`ach_${id}`)) {
    return <span className={cn("cup-ach-blank", className)}>?</span>;
  }
  return (
    <CupImg
      art={art}
      id={`ach_${id}`}
      className={className}
      alt={text.achievement(id, "name")}
    />
  );
}

function Toast({
  view,
  earned,
  index,
}: Readonly<{ view: CupheadView; earned: CupheadEarned; index: number }>) {
  const { art, text } = view;
  const name = text.achievement(earned.id, "name");
  const description = text.achievement(earned.id, "description");
  const date = earned.earnedAtMs ? text.date(earned.earnedAtMs) : null;
  const paper = art.src("toast");
  return (
    <button
      type="button"
      className={cn("cup-tw cup-ach-toast", {
        "cup-ach-toast--bare": !paper,
      })}
      style={
        {
          "--i": index,
          backgroundImage: paper ? `url("${paper}")` : undefined,
        } as CSSProperties
      }
    >
      <Medal view={view} id={earned.id} />
      <span className="cup-ach-toast__text">
        <b>{name}</b>
        <span>{date ? `${description} · ${date}` : description}</span>
      </span>
      <span className="cup-tp">
        <b>{name}</b>
        {description}
        {date && <em>{date}</em>}
      </span>
    </button>
  );
}

function Medals({ view }: Readonly<{ view: CupheadView }>) {
  const { art, text, data } = view;
  const { t } = useTranslation("user_profile");
  const seen = useCupheadSeen();
  const earned = newestOf(readAchievements(data).earned);
  const got = new Set(earned.map(({ id }) => id));
  const ids = text.achievements;
  const owned = ids.filter((id) => got.has(id)).length;

  return (
    <CupCard
      art={art}
      sheet="blank"
      design={[400, 440]}
      className={cn("cup-ach", { "cup-ach--seen": seen })}
    >
      {earned[0] ? (
        <Toast view={view} earned={earned[0]} index={0} />
      ) : (
        <p className="cup-ach-none">{text.game("noach")}</p>
      )}
      <div className="cup-ach-head">
        <b>{text.game("ach")}</b>
        <span>
          {owned}
          <small>/{ids.length}</small>
        </span>
      </div>
      <div className="cup-ach-grid">
        <div>
          {ids.map((id, index) => (
            <button
              key={id}
              type="button"
              className={cn("cup-tw cup-ach-medal", {
                "cup-ach-medal--off": !got.has(id),
              })}
              aria-description={t(
                got.has(id) ? "widget_cup_ach_earned" : "widget_cup_ach_locked"
              )}
              style={{ "--i": index } as CSSProperties}
            >
              <Medal view={view} id={id} />
              <span className="cup-tp">
                <b>{text.achievement(id, "name")}</b>
                {text.achievement(id, "description")}
              </span>
            </button>
          ))}
        </div>
      </div>
    </CupCard>
  );
}

function Newest({ view }: Readonly<{ view: CupheadView }>) {
  const { art, text, data } = view;
  const seen = useCupheadSeen();
  const earned = newestOf(readAchievements(data).earned);
  const ids = text.achievements;
  const owned = earned.filter(({ id }) => ids.includes(id)).length;
  const share = ids.length ? owned / ids.length : 0;

  return (
    <CupCard
      art={art}
      sheet="blank"
      design={[420, 400]}
      className={cn("cup-ach cup-ach--newest", { "cup-ach--seen": seen })}
    >
      <div className="cup-ach-ring">
        <span className="cup-ach-big">
          {owned}
          <small>/{ids.length}</small>
        </span>
        <span className="cup-ach-bar">
          <i style={{ width: `${share * 100}%` }} />
        </span>
      </div>
      {earned.length === 0 && (
        <p className="cup-ach-none">{text.game("noach")}</p>
      )}
      {earned.slice(0, NEWEST_COUNT).map((item, index) => (
        <Toast key={item.id} view={view} earned={item} index={index} />
      ))}
    </CupCard>
  );
}

export function CupAchWidget(props: Readonly<WidgetProps>) {
  const { t } = useTranslation("user_profile");
  return (
    <CupheadWidget
      {...props}
      type="g_cup_ach"
      emptyText={(data) =>
        readAchievements(data).tracked ? null : t("widget_cup_ach_untracked")
      }
      render={(view) =>
        readAchView(view.settings) === "newest" ? (
          <Newest view={view} />
        ) : (
          <Medals view={view} />
        )
      }
    />
  );
}
