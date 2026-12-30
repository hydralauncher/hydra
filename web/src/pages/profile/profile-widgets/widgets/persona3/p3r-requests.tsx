import {
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
  type TransitionEvent,
} from "react";
import cn from "classnames";
import { mapRecords, readNum } from "../slot-game/raw-read";
import { readText, shortDate } from "./p3r-data";
import {
  EmptyPlate,
  Fit,
  formatNumber,
  pick,
  Sp,
  Tip,
  TipHead,
  useP3R,
} from "./p3r-kit";
import type { RequestInfo, Word } from "./p3r-text";
import { Arrow, Tile, tileWidth, type TileLayout } from "./p3r-tile";
import type { P3RCardProps } from "./p3r-widget";

const VISIBLE = 6;
const ROW = 25;

interface Request {
  number: number;
  done: boolean;
}

function Digits({ value, h }: { value: number; h: number }) {
  return (
    <>
      {Array.from(String(value), (digit, index) => (
        <Sp key={index} id={`qd:${digit}`} h={h} />
      ))}
    </>
  );
}

function RequestTip({
  info,
  done,
}: Readonly<{ info: RequestInfo; done: boolean }>) {
  const view = useP3R();
  const reward = info.r;
  return (
    <Tip className="kq6">
      <TipHead
        title={
          <span className="q6t">
            <Sp id="qx:task" h={19} />
          </span>
        }
        side={
          <span className="bf6">
            {[0, 1, 2, 3, 4].map((index) => (
              <Sp
                key={index}
                id={`bf:${index < info.d ? "c" : "w"}`}
                h={15}
                className={index < info.d ? "" : "o"}
              />
            ))}
          </span>
        }
      />
      <p>{pick(view, info.k)}</p>
      {reward !== 0 && (
        <div className="rw6">
          <Sp id={`rw:${view.pt ? "pt-BR" : "en"}`} h={30} maxW={84} />
          <b>
            {typeof reward === "number"
              ? `¥${formatNumber(view, reward)}`
              : `${pick(view, reward[1])}${reward[0] > 1 ? ` ×${reward[0]}` : ""}`}
          </b>
          {done && <Sp id="qx:earn" h={30} maxW={78} className="er6" />}
        </div>
      )}
      {info.e !== 0 && (
        <div className="dl6">
          <Sp id="qx:dl" h={11} maxW={92} />
          <b>{shortDate(view, info.e[0], info.e[1])}</b>
        </div>
      )}
    </Tip>
  );
}

function Board({ id }: { id: string }) {
  const view = useP3R();
  const word = view.text.requests.word[view.pt ? "pt" : "en"];
  const zoom = Math.min(0.27, 206 / (word[0] || 1), 42 / (word[1] || 1));
  const layer = (kind: string, path: Word, fill: string) => (
    <g clipPath={`url(#${id}-${kind})`}>
      <g
        transform={`translate(174 ${(68 - path[1] * zoom).toFixed(1)}) rotate(-9.4) scale(${zoom.toFixed(3)})`}
        fill={fill}
      >
        <path d={path[2]} />
      </g>
    </g>
  );
  return (
    <svg className="bd6" viewBox="0 0 708 348" aria-hidden="true">
      <defs>
        <clipPath id={`${id}-w`}>
          <path d="M138 30L320 0H540L166 62Z" />
        </clipPath>
        <clipPath id={`${id}-p`}>
          <path d="M166 62L540 0H648L764 560H288Z" />
        </clipPath>
      </defs>
      <path d="M130 31L317 0H540L166 62L288 560H274L116 58Z" fill="#fff" />
      <path d="M648 0H676L792 560H764Z" fill="#0a12a0" opacity=".75" />
      <path d="M166 62L540 0H648L764 560H288Z" fill="#14186c" />
      <g clipPath={`url(#${id}-p)`}>
        <g
          transform="translate(182 -76) rotate(-9.4) scale(.42)"
          fill="#0a0c46"
        >
          <path d={view.text.grid[2]} />
        </g>
      </g>
      {layer("w", word, "#b3b4ba")}
      {layer("p", word, "#0d1058")}
    </svg>
  );
}

export function RequestsCard({
  data,
  size,
  aigis,
  widgetId,
}: Readonly<P3RCardProps>) {
  const view = useP3R();
  const [selected, setSelected] = useState(0);
  const [first, setFirst] = useState(0);
  const pending = useRef<HTMLElement | null>(null);
  const [layout, setLayout] = useState<TileLayout>({
    w: 0,
    h: 0,
    phone: false,
  });
  const height = tileWidth(size.h);
  const spare = !layout.phone && layout.h ? Math.max(0, layout.h - height) : 0;
  const visible = VISIBLE + Math.floor(spare / ROW);
  const table = view.text.requests[aigis ? "aigis" : "main"];
  const list = mapRecords<Request>(data.requests, (item) => {
    const number = readNum(item, "number");
    return table[number]
      ? { number, done: readText(item, "status") === "completed" }
      : null;
  }).sort((a, b) => Number(a.done) - Number(b.done) || b.number - a.number);
  const completed = readNum(data, "completed");
  const total = readNum(data, "total");
  const current = Math.min(selected, Math.max(0, list.length - 1));
  const elizabeth = (
    <div className="ez6" aria-hidden="true">
      <Sp id="el:b" h={232} className="eb6" />
      <Sp id="el:h" h={232} className="eh6" />
      <Sp id="el:c" h={232} className="ec6" />
    </div>
  );
  const board = <Board id={`p3r-board-${widgetId}`} />;
  const title = view.t("widget_p3r_requests");

  if (!list.length) {
    return (
      <Tile
        size={size}
        name="req6"
        fit="column"
        phone
        className="e6"
        summary={view.t("widget_p3r_empty_requests")}
      >
        {board}
        {elizabeth}
        <EmptyPlate text={view.t("widget_p3r_empty_requests")} max={330} />
      </Tile>
    );
  }

  const last = Math.max(0, list.length - visible);
  const scrollTo = (next: number) => {
    const top = Math.max(0, Math.min(last, next));
    setFirst(top);
    return top;
  };
  const choose = (next: number) => {
    const index = Math.max(0, Math.min(list.length - 1, next));
    setSelected(index);
    return scrollTo(
      index > first + visible - 1 ? index - visible + 1 : Math.min(index, first)
    );
  };
  const onKeyDown = (event: KeyboardEvent) => {
    const moves: Record<string, number> = {
      ArrowDown: current + 1,
      ArrowUp: current - 1,
      PageDown: current + visible,
      PageUp: current - visible,
      Home: 0,
      End: list.length - 1,
    };
    if (!(event.key in moves)) return;
    event.preventDefault();
    const index = Math.max(0, Math.min(list.length - 1, moves[event.key]));
    const row = event.currentTarget.querySelectorAll<HTMLElement>(".r6")[index];
    const scrolls = choose(index) !== first;
    pending.current = scrolls ? row : null;
    const target = scrolls ? (event.currentTarget as HTMLElement) : row;
    target?.focus({ preventScroll: true });
  };
  const onListSettled = (event: TransitionEvent) => {
    if (event.target !== event.currentTarget) return;
    const row = pending.current;
    pending.current = null;
    if (row?.closest(".tl") === document.activeElement) {
      row.focus({ preventScroll: true });
    }
  };
  const thumb = Math.max(16, (visible / list.length) * visible * ROW);
  const thumbTop =
    ((visible * ROW - thumb) * first) / Math.max(1, list.length - visible);

  return (
    <Tile
      size={size}
      name="req6"
      fit="column"
      phone
      onLayout={setLayout}
      style={
        {
          "--x": `${spare}px`,
          "--n": visible,
        } as CSSProperties
      }
      summary={`${title} ${completed}/${total}`}
      interactive
      tabIndex={0}
      onKeyDown={onKeyDown}
    >
      {board}
      {elizabeth}
      <div className="ct6">
        <b>
          <Digits value={completed} h={27} />
        </b>
        <i />
        <span>
          <Digits value={total} h={17} />
        </span>
      </div>
      <div className="hd6" aria-hidden="true">
        {(
          [
            ["no", 10, 32],
            ["quest", 12, 120],
            ["dl", 10.5, 66],
            ["st", 10.5, 74],
          ] as const
        ).map(([key, h, w]) => (
          <span key={key}>
            <Sp id={`qx:${key}`} h={h} maxW={w} />
          </span>
        ))}
      </div>
      <div className="vw6">
        <div
          className="ls6"
          role="listbox"
          aria-label={title}
          style={{ transform: `translateY(${-first * ROW}px)` }}
          onTransitionEnd={onListSettled}
        >
          {list.map((request, index) => {
            const info = table[request.number];
            const status = request.done ? "c" : "a";
            return (
              <button
                key={request.number}
                type="button"
                className={cn("r6 p3r-host", status, index === current && "on")}
                role="option"
                aria-selected={index === current}
                tabIndex={-1}
                onClick={() => setSelected(index)}
              >
                <span className="n6">
                  <Digits value={request.number} h={17} />
                </span>
                <b>
                  <Fit max={layout.phone ? 188 : 292}>{pick(view, info.t)}</Fit>
                </b>
                <span className="d6">
                  {info.e ? shortDate(view, info.e[0], info.e[1]) : <i />}
                </span>
                <span className="p6">
                  <Sp id={`qx:${status}`} h={13} maxW={68} />
                </span>
                <RequestTip info={info} done={request.done} />
              </button>
            );
          })}
        </div>
      </div>
      {list.length > visible && (
        <>
          <span className="sb6">
            <i style={{ height: thumb, top: thumbTop }} />
          </span>
          <Arrow
            className="ar6 up"
            aria-label={view.t("widget_p3r_previous")}
            onClick={() => scrollTo(first - 3)}
          />
          <Arrow
            className="ar6 dn"
            aria-label={view.t("widget_p3r_next")}
            onClick={() => scrollTo(first + 3)}
          />
        </>
      )}
      <div className="tb6">
        <i className="tk6" />
        <div className="nm6">
          <b>Elizabeth</b>
        </div>
        <div className="tx6" aria-live="polite">
          <Fit as="p" max={68} tall>
            {pick(view, table[list[current].number].h)}
          </Fit>
        </div>
        <i className="nx6" />
      </div>
    </Tile>
  );
}
