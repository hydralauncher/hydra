import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type MouseEvent,
} from "react";
import cn from "classnames";
import { WidgetEmpty } from "../widget-empty";
import { mapRecords, readFlag, readId, readNum } from "../slot-game/raw-read";
import {
  heroName,
  readDate,
  readMoonAge,
  readRecord,
  readText,
  shortDate,
} from "./p3r-data";
import { EmptyPlate, playTime, useP3R } from "./p3r-kit";
import { Arrow, Tile, tileWidth, type TileLayout } from "./p3r-tile";
import type { P3RCardProps } from "./p3r-widget";
import {
  paint,
  savesView,
  visibleRows,
  type AtlasName,
  type SaveRow,
  type SavesScene,
} from "./saves-renderer";

const SLOTS = 20;
const SLOPE = 564 / 1920;
const ATLASES: readonly AtlasName[] = ["c", "a", "en", "pt"];
const DIFFICULTIES = ["peaceful", "easy", "normal", "hard", "merciless"];
const TIMES = [
  "early_morning",
  "morning",
  "am",
  "noon",
  "pm",
  "after_school",
  "night",
  "dark_hour",
  "midnight",
];

function useAtlasImages() {
  const { art } = useP3R();
  const [images, setImages] = useState<SavesScene["images"]>({});
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let cancelled = false;
    for (const name of ATLASES) {
      const url = art.src(`sv-${name}`);
      if (!url) continue;
      const image = new Image();
      image.crossOrigin = "anonymous";
      image.onload = () => {
        if (!cancelled) {
          setImages((current) => ({ ...current, [name]: image }));
        }
      };
      image.onerror = () => {
        if (!cancelled) setFailed(true);
      };
      image.src = url;
    }
    return () => {
      cancelled = true;
    };
  }, [art]);
  return { images, failed };
}

export function SavesCard({ data, size, aigis }: Readonly<P3RCardProps>) {
  const view = useP3R();
  const { images, failed } = useAtlasImages();
  const canvas = useRef<HTMLCanvasElement>(null);
  const rows = useMemo(() => {
    const entries = mapRecords<[number, SaveRow, boolean]>(
      data.saves,
      (item) => {
        const number = readNum(item, "number");
        const date = readDate(item.date);
        if (number < 1 || !date) return null;
        const time = TIMES.indexOf(
          readText(readRecord(item.date), "timeOfDay")
        );
        const difficulty = DIFFICULTIES.indexOf(readId(item, "difficulty"));
        const location = readText(item, "location");
        return [
          number,
          {
            month: date.month,
            day: date.day,
            weekday: date.weekday,
            time: time < 0 ? null : 101 + time,
            moon: readMoonAge(item.moonAge),
            level: readNum(item, "level"),
            difficulty: difficulty < 0 ? null : difficulty,
            seconds: readNum(item, "playtimeSeconds"),
            name: heroName(view, item.name, aigis),
            place: (view.pt && view.text.places[location]) || location,
            cleared: readFlag(item, "cleared"),
            aigis,
          },
          readFlag(item, "latest"),
        ];
      }
    );
    return {
      map: new Map(entries.map(([number, row]) => [number, row])),
      latest: entries.find(([, , latest]) => latest)?.[0] ?? 1,
      highest: Math.max(0, ...entries.map(([number]) => number)),
    };
  }, [data.saves, view, aigis]);

  const [layout, setLayout] = useState<TileLayout>({
    w: 0,
    h: 0,
    phone: false,
  });
  const screen = savesView(layout.w, layout.h, layout.phone);
  const visible = visibleRows(screen);
  const extra =
    !screen.phone && layout.w
      ? Math.max(0, layout.w - tileWidth(size.w)) / 2 / screen.zoom
      : 0;
  const count = Math.max(SLOTS, rows.highest);
  const last = count - visible;
  const clampScroll = (value: number) => Math.max(0, Math.min(last, value));
  const [chosen, setChosen] = useState<number | null>(null);
  const [turned, setTurned] = useState<number | null>(null);
  const selected = chosen ?? rows.latest - 1;
  const scroll = clampScroll(turned ?? selected - 1);
  const empty = rows.map.size === 0;

  useEffect(() => {
    const element = canvas.current;
    if (!element) return;
    const scene: SavesScene = {
      atlas: view.text.saves.atlas,
      images,
      language: view.pt ? "pt" : "en",
      rows: rows.map,
      count: empty ? SLOTS : count,
      selected: empty ? -10 : selected,
      scroll: empty ? 0 : scroll,
      view: screen,
    };
    const draw = () => paint(scene, element);
    draw();
    let cancelled = false;
    document.fonts?.ready
      .then(() => {
        if (!cancelled) draw();
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  });

  const language = view.pt ? "pt" : "en";
  const word = view.text.saves.word[language];
  const path = typeof word === "string" ? word : "";
  const banner = view.text.saves.atlas[language]["129"];
  const bannerImage = view.art.src(`sv-${language}`);
  const describe = (index: number) => {
    const row = rows.map.get(index + 1);
    const slot = `${view.t("widget_p3r_slot")} ${index + 1}: `;
    if (!row) return slot + view.t("widget_p3r_empty_slot");
    return `${slot}${shortDate(view, row.month, row.day)}, ${row.place}, ${view.t("widget_p3r_level_short")} ${row.level}, ${row.name}, ${playTime(row.seconds)}`;
  };

  const go = (next: number) => {
    const index = Math.max(0, Math.min(count - 1, next));
    let top = scroll;
    if (index - top > visible - 2) top = index - visible + 2;
    if (index - top < 1) top = index - 1;
    setChosen(index);
    setTurned(clampScroll(top));
  };
  const onKeyDown = (event: KeyboardEvent) => {
    const moves: Record<string, number> = {
      ArrowDown: selected + 1,
      ArrowUp: selected - 1,
      Home: 0,
      End: count - 1,
    };
    if (!(event.key in moves)) return;
    event.preventDefault();
    go(moves[event.key]);
  };
  const onClick = (event: MouseEvent<HTMLCanvasElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    const y = ((event.clientY - box.top) / box.height) * screen.height;
    const top = 119 + (selected - scroll) * 130;
    if (y >= top && y <= top + 170) return;
    if (y < 104) return;
    const index = Math.floor((y - 144) / 130 + scroll);
    if (index >= scroll && index < count && index < scroll + visible) {
      setChosen(index);
      setTurned(scroll);
    }
  };

  if (failed) {
    return (
      <WidgetEmpty
        label={view.t("widget_g_p3r_saves_name")}
        text={view.t("widget_p3r_empty_not_loaded")}
      />
    );
  }

  return (
    <Tile
      size={size}
      name="sv8"
      fit="column"
      phone
      onLayout={setLayout}
      className={cn(empty ? "e8" : aigis && "ax8")}
      summary={
        empty
          ? view.t("widget_p3r_empty_saves")
          : `${view.t("widget_p3r_saves")}. ${describe(selected)}`
      }
      interactive
      tabIndex={empty ? undefined : 0}
      onKeyDown={empty ? undefined : onKeyDown}
    >
      <div className="ld8">
        <svg className="bs8" viewBox="0 0 1920 1200">
          <path
            fill="#fff"
            d={`M${-extra} 0H${1920 + extra}V${585 + extra * SLOPE}L${-extra} ${21 - extra * SLOPE}Z`}
          />
          <path fill="#030d68" d={`M${1520 + extra} 0h400v117Z`} />
          <g
            className="lg8"
            fillRule="evenodd"
            transform={`translate(${extra} 0)`}
          >
            <path
              transform="translate(1362 224) rotate(16.5)"
              fill="#d8d7da"
              d={path}
            />
            <path
              transform="translate(1362 180) rotate(16.5)"
              fill="none"
              stroke="#d2d2d2"
              strokeWidth="7"
              d={path}
            />
          </g>
        </svg>
        <span className="tr8">
          <i
            className="tk8"
            style={{ "--i8": empty ? 0 : scroll / last } as React.CSSProperties}
          />
        </span>
      </div>
      <canvas
        ref={canvas}
        className="cv8"
        onClick={empty ? undefined : onClick}
      />
      {banner && (
        <span className="pm8" style={{ marginLeft: extra * screen.zoom }}>
          <i
            style={{
              left: view.pt ? 1600 : 1650,
              transform: view.pt ? "scale(0.95)" : "scale(1)",
              width: banner[2],
              height: banner[3],
              background: `url(${JSON.stringify(bannerImage)}) -${banner[0]}px -${banner[1]}px`,
            }}
          />
        </span>
      )}
      {empty ? (
        <EmptyPlate text={view.t("widget_p3r_empty_saves")} max={520} />
      ) : (
        <>
          <Arrow
            className="ab8 up"
            aria-label={view.t("widget_p3r_previous")}
            onClick={() => {
              setChosen(selected);
              setTurned(clampScroll(scroll - 3));
            }}
          />
          <Arrow
            className="ab8 dn"
            aria-label={view.t("widget_p3r_next")}
            onClick={() => {
              setChosen(selected);
              setTurned(clampScroll(scroll + 3));
            }}
          />
        </>
      )}
    </Tile>
  );
}
