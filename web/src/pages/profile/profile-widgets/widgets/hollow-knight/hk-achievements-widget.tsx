import {
  useEffect,
  useMemo,
  useRef,
  type CSSProperties,
  type ReactNode,
  type RefObject,
} from "react";
import cn from "classnames";
import type { WidgetProps } from "../widget-props";
import { HkView, HollowKnightWidget, hkArt } from "./hollow-knight-widget";
import { useCharmCursor, usePicked } from "./hk-charms-widget";
import { HK_ACHIEVEMENTS, HK_VSIZE } from "./hollow-knight-game-text";
import { readHkAchievements } from "./hollow-knight-data";
import "./hk-achievements.scss";

const DUST_COUNT = 8;

interface Achievement {
  id: string;
  earned: boolean;
  icon: string;
  title: string;
  description: string;
  unlockedAt: number;
  unlockDate: string;
}

interface Achievements {
  list: Achievement[];
  count: number;
  total: number;
  latest: Achievement | null;
}

const iconId = (id: string) => `game/ach/${id}`;

function useAchievements(view: HkView): Achievements {
  const { data, text, art } = view;
  return useMemo(() => {
    const unlocked = new Map(
      readHkAchievements(data).unlocked.map((item) => [
        item.id,
        item.unlockedAt,
      ])
    );
    const list = HK_ACHIEVEMENTS.map(([id, hidden]): Achievement => {
      const earned = unlocked.has(id);
      const secret = hidden && !earned;
      const unlockedAt = unlocked.get(id) ?? 0;
      return {
        id,
        earned,
        icon: hkArt(art, iconId(secret ? "secret" : id.toLowerCase())),
        title: secret
          ? text.achievementUi("secretTitle")
          : text.achievementName(id),
        description: secret
          ? text.achievementUi("secretDesc")
          : text.achievementDescription(id),
        unlockedAt,
        unlockDate: unlockedAt ? text.date(unlockedAt) : "",
      };
    });
    const earned = list.filter((item) => item.earned);
    const latest = earned.reduce<Achievement | null>(
      (best, item) =>
        !best || item.unlockedAt >= best.unlockedAt ? item : best,
      null
    );
    return { list, count: earned.length, total: list.length, latest };
  }, [data, text, art]);
}

const Icon = ({ item }: Readonly<{ item: Achievement }>) => (
  <img
    className={cn("ach-ic", { "is-off": !item.earned })}
    src={item.icon}
    alt=""
    draggable={false}
  />
);

const Tip = ({
  item,
  brief,
}: Readonly<{ item: Achievement; brief?: boolean }>) => (
  <span className="hk-tp" aria-hidden="true">
    <b>{item.title}</b>
    {!brief && <small>{item.description}</small>}
    {item.unlockDate && <small>{item.unlockDate}</small>}
  </span>
);

type AchievementVariant =
  | "full"
  | "mid"
  | "wall"
  | "short"
  | "midshort"
  | "tall"
  | "grid"
  | "popup"
  | "count";

function Screen({
  variant,
  className,
  label,
  role = "group",
  screenRef,
  children,
}: Readonly<{
  variant: AchievementVariant;
  className?: string;
  label: string;
  role?: "group" | "img";
  screenRef?: RefObject<HTMLDivElement | null>;
  children: ReactNode;
}>) {
  const size: keyof typeof HK_VSIZE = `achievements~${variant}`;
  const [w, h] = HK_VSIZE[size];
  const style = {
    "--u": `calc(100cqw / ${w})`,
    aspectRatio: `${w} / ${h}`,
  } as CSSProperties;
  return (
    <section
      className={cn("hk v-card", `v-achievements-${variant}`)}
      role={role}
      aria-label={label}
    >
      <div
        ref={screenRef}
        className={cn("screen vs ach-screen", className)}
        style={style}
      >
        <div className="haze" aria-hidden="true" />
        <div className="dust" aria-hidden="true">
          {Array.from({ length: DUST_COUNT }, (_, index) => (
            <i key={index} />
          ))}
        </div>
        {children}
      </div>
    </section>
  );
}

const Header = ({ view }: Readonly<{ view: HkView }>) => (
  <header className="ach-head">
    <h1>{view.text.achievementUi("title")}</h1>
    <i className="ach-fleur" aria-hidden="true" />
  </header>
);

const labelOf = (view: HkView, data: Achievements) =>
  `Hollow Knight · ${view.text.achievementUi("title")}: ${data.count} / ${data.total}`;

function useScrollBar() {
  const listRef = useRef<HTMLDivElement>(null);
  const barRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const list = listRef.current;
    const bar = barRef.current;
    const handle = bar?.querySelector("i");
    if (!list || !bar || !handle) return;
    const update = () => {
      const max = list.scrollHeight - list.clientHeight;
      bar.hidden = max <= 1;
      const room = Math.max(0, bar.clientHeight - handle.offsetHeight);
      handle.style.top = `${(max > 0 ? list.scrollTop / max : 0) * room}px`;
    };
    list.addEventListener("scroll", update, { passive: true });
    const observer = new ResizeObserver(update);
    observer.observe(list);
    update();
    return () => {
      list.removeEventListener("scroll", update);
      observer.disconnect();
    };
  }, []);
  return { listRef, barRef };
}

function AchievementList({ view }: Readonly<{ view: HkView }>) {
  const data = useAchievements(view);
  const { listRef, barRef } = useScrollBar();
  const short = view.variant === "short" || view.variant === "midshort";
  return (
    <Screen
      variant={view.variant as AchievementVariant}
      className={cn({
        "is-short": short,
        "is-tall": view.variant === "tall",
      })}
      label={labelOf(view, data)}
    >
      <Header view={view} />
      <p className="ach-n">
        {data.count} / {data.total}
      </p>
      <div className="ach-scroll" ref={listRef} tabIndex={0}>
        <ul className="ach-list">
          {data.list.map((item) => (
            <li
              key={item.id}
              className={cn("ach-row", {
                "is-off": !item.earned,
                "hk-tw": item.unlockedAt,
              })}
            >
              <Icon item={item} />
              <div className="ach-tx">
                <h3>{item.title}</h3>
                <p>{item.description}</p>
              </div>
              {item.unlockedAt > 0 && <Tip item={item} brief />}
            </li>
          ))}
        </ul>
      </div>
      <div className="ach-bar" ref={barRef} aria-hidden="true">
        <i />
      </div>
    </Screen>
  );
}

function AchievementWall({ view }: Readonly<{ view: HkView }>) {
  const data = useAchievements(view);
  return (
    <Screen
      variant="wall"
      className="aw-screen"
      label={labelOf(view, data)}
      role="img"
    >
      <Header view={view} />
      <div className="aw-wall">
        {data.list.map((item) => (
          <span key={item.id} className="hk-tw">
            <Icon item={item} />
            <Tip item={item} />
          </span>
        ))}
      </div>
      <p className="aw-n">
        {data.count} / {data.total}
      </p>
    </Screen>
  );
}

function AchievementGrid({ view }: Readonly<{ view: HkView }>) {
  const data = useAchievements(view);
  const screenRef = useRef<HTMLDivElement>(null);
  const cursorRef = useRef<HTMLElement>(null);
  const first = data.latest ?? data.list[0];
  const [picked, onPick] = usePicked(null);
  const selected = data.list.find((item) => item.id === picked.key) ?? first;
  useCharmCursor(screenRef, cursorRef, selected.id, picked.animate);
  return (
    <Screen
      variant="grid"
      className="ag-screen has-cursor"
      label={labelOf(view, data)}
      screenRef={screenRef}
    >
      <div className="ag-grid">
        {data.list.map((item) => (
          <button
            key={item.id}
            type="button"
            className="ag-cell hk-tw"
            data-pick={item.id}
            aria-pressed={item.id === selected.id}
            aria-label={
              item.earned
                ? item.title
                : `${item.title}, ${view.text.ui("not earned")}`
            }
            onClick={() => onPick(item.id)}
            onFocus={() => onPick(item.id)}
          >
            <Icon item={item} />
            <Tip item={item} />
          </button>
        ))}
      </div>
      <div
        className={cn("ag-detail", { "is-off": !selected.earned })}
        aria-live="polite"
      >
        <span className="ag-art">
          <Icon item={selected} />
        </span>
        <div className="ach-tx">
          <h3>{selected.title}</h3>
          <p>{selected.description}</p>
          {selected.unlockDate && (
            <p className="ach-at">{selected.unlockDate}</p>
          )}
        </div>
        <span className="ag-n">
          {data.count} / {data.total}
        </span>
      </div>
      <i ref={cursorRef} className="charm-cursor" aria-hidden="true" hidden />
    </Screen>
  );
}

function AchievementPopup({ view }: Readonly<{ view: HkView }>) {
  const data = useAchievements(view);
  const item = data.latest;
  return (
    <Screen
      variant="popup"
      className="ap-screen"
      label={[labelOf(view, data), item?.title, item?.unlockDate]
        .filter(Boolean)
        .join(", ")}
      role="img"
    >
      <i className="ap-fleur" aria-hidden="true" />
      {item ? (
        <>
          <span className="ap-art">
            <i className="ap-board" aria-hidden="true" />
            <Icon item={item} />
          </span>
          <div className="ach-tx">
            <h3>{item.title}</h3>
            <p>
              {item.description}
              {item.unlockDate && (
                <span className="ach-at">{item.unlockDate}</span>
              )}
            </p>
          </div>
        </>
      ) : (
        <div className="ach-tx is-none">
          <h3>{view.text.achievementUi("title")}</h3>
          <p>{view.text.ui("None earned yet.")}</p>
        </div>
      )}
    </Screen>
  );
}

function AchievementCount({ view }: Readonly<{ view: HkView }>) {
  const data = useAchievements(view);
  const item = data.latest;
  return (
    <Screen
      variant="count"
      className={cn("ac-screen", { "hk-tw": item })}
      label={labelOf(view, data) + (item ? `, ${item.title}` : "")}
      role="img"
    >
      <span className="ac-art">
        <i className="ap-board" aria-hidden="true" />
        {item ? (
          <Icon item={item} />
        ) : (
          <img
            className="ach-ic is-off"
            src={hkArt(view.art, iconId("secret"))}
            alt=""
          />
        )}
      </span>
      <div className="ac-body">
        <h2>{view.text.achievementUi("title")}</h2>
        <p className="ac-n">
          {data.count}
          <small> / {data.total}</small>
        </p>
        {item && <p className="ac-last">{item.title}</p>}
      </div>
      {item && <Tip item={item} />}
    </Screen>
  );
}

const ICON_CARDS = {
  wall: AchievementWall,
  grid: AchievementGrid,
  popup: AchievementPopup,
  count: AchievementCount,
} as const;

export function HkAchievementsWidget(props: Readonly<WidgetProps>) {
  return (
    <HollowKnightWidget
      {...props}
      type="g_hk_achievements"
      render={(view) => <AchievementList key={view.variant} view={view} />}
    />
  );
}

export function HkAchievementIconsWidget(props: Readonly<WidgetProps>) {
  return (
    <HollowKnightWidget
      {...props}
      type="g_hk_achievement_icons"
      render={(view) => {
        const Card =
          ICON_CARDS[view.variant as keyof typeof ICON_CARDS] ??
          AchievementWall;
        return <Card view={view} />;
      }}
    />
  );
}
