import {
  Fragment,
  useLayoutEffect,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import type { WidgetProps } from "../widget-props";
import type { GameArt } from "../slot-game/game-art";
import { hasDlcProgress } from "./cuphead-bosses";
import { readList } from "./cuphead-data";
import { CupMini, CupMug, CupGrade } from "./cuphead-parts";
import { CupCard, CupSheet, type SheetSpec } from "./cuphead-sheet";
import {
  CUPHEAD_CONTRACT_BOSSES,
  CUPHEAD_DLC_ISLE,
  CUPHEAD_ISLES,
  CUPHEAD_MINI_BOSSES,
  formatTime,
  gradeRank,
  isContract,
  levelOf,
} from "./cuphead-tables";
import type { CupheadLevels } from "./cuphead-types";
import type { CupheadText } from "./cuphead-text";
import {
  CupheadWidget,
  useCupheadSeen,
  type CupheadView,
} from "./cuphead-widget";
import "./cuphead-list.scss";

const LIST_WIDTH = 574;
const LIST_HEIGHT = 652;
const LIST_SPEC: Omit<SheetSpec, "id"> = {
  size: [LIST_WIDTH, LIST_HEIGHT],
  crop: [5, 3, 4, 4],
  inset: [0, 0, 0, 0],
  xs: [
    [40, 118],
    [430, 540],
  ],
  lower: {
    from: 180,
    xs: [
      [95, 200],
      [376, 446],
    ],
  },
  ys: [200, 560],
  minHeight: LIST_HEIGHT - 9,
};
const LIST_SPECS: Readonly<Record<"cl_bg" | "cl_bg0", SheetSpec>> = {
  cl_bg: { id: "cl_bg", ...LIST_SPEC },
  cl_bg0: { id: "cl_bg0", ...LIST_SPEC },
};
const ROW_SPREAD = 8;
const ROW_TOP = 283;
const ROW_STEP = 35.3;
const HELL_DEVIL_TOP = 426;
const FINAL_BOSSES = ["king_dice", "the_devil"] as const;
const FILL_PLACEHOLDER = ". ".repeat(40);
const A_MINUS = gradeRank("a_minus");
const LAST_TAB = 4;
const HELL_TAB = 3;
const TAB_KEYS = ["CL1", "CL2", "CL3", "CLF", "CLD"];

const cssUrl = (art: GameArt, id: string) => `url("${art.src(id) ?? ""}")`;

const listPaper = (text: CupheadText): "cl_bg" | "cl_bg0" =>
  text.lang === "pt" ? "cl_bg0" : "cl_bg";

const clock = (ms: number | null) => {
  if (!ms) return "–";
  const seconds = Math.floor(ms / 1000);
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
};

const allCompleted = (levels: CupheadLevels, keys: readonly string[]) =>
  keys.every((key) => levelOf(levels, key).completed);

const signedContracts = (levels: CupheadLevels) =>
  CUPHEAD_CONTRACT_BOSSES.filter((id) => isContract(levelOf(levels, id)));

const unlockedTabs = (levels: CupheadLevels) => {
  if (!allCompleted(levels, CUPHEAD_ISLES[0].bosses)) return 1;
  if (!allCompleted(levels, CUPHEAD_ISLES[1].bosses)) return 2;
  if (!allCompleted(levels, CUPHEAD_ISLES[2].bosses)) return 3;
  return 4;
};

interface ChecklistRowProps {
  id: string;
  top: number;
  box: boolean;
  fin: boolean;
  index: number;
  levels: CupheadLevels;
  text: CupheadText;
}

function ChecklistRow({
  id,
  top,
  box,
  fin,
  index,
  levels,
  text,
}: Readonly<ChecklistRowProps>) {
  const level = levelOf(levels, id);
  const known = level.played || level.completed;
  const mark = box && level.completed ? level.difficulty : null;
  const order = { "--i": index } as CSSProperties;
  return (
    <div
      className={cn("cup-list-r", { "cup-list-r--nb": fin })}
      style={{ top: `calc(var(--u) * ${top})` }}
    >
      <span>
        {box && (
          <span className="cup-list-bx">
            {mark === "expert" && (
              <span className="cup-list-st" style={order} />
            )}
            {mark === "regular" && (
              <span className="cup-list-ck" style={order} />
            )}
          </span>
        )}
      </span>
      <span className="cup-list-nm">
        <b>{known ? text.level(id) : "?????"}</b>
        <i>{FILL_PLACEHOLDER}</i>
      </span>
      <span className="cup-list-gr">
        {level.completed && level.grade ? (
          <CupGrade grade={level.grade} />
        ) : (
          "?"
        )}
      </span>
      <span className="cup-list-tm">
        {level.completed && level.timeMs ? clock(level.timeMs) : "?"}
      </span>
    </div>
  );
}

interface PageProps {
  active: boolean;
  tab: number;
  levels: CupheadLevels;
  text: CupheadText;
  spread: number;
}

function ChecklistPage({
  active,
  tab,
  levels,
  text,
  spread,
}: Readonly<PageProps>) {
  let header: ReactNode = text.game("contract");
  if (tab === HELL_TAB) header = text.game("nocontract");
  else if (tab === LAST_TAB) header = "";

  let body: ReactNode;
  const step = ROW_STEP + spread;
  const rowTop = (row: number) => ROW_TOP + step * row;
  if (tab === LAST_TAB) {
    const saltbaker = levelOf(levels, "chef_saltbaker");
    body = (
      <>
        {CUPHEAD_DLC_ISLE.bosses.slice(0, 5).map((id, row) => (
          <ChecklistRow
            key={id}
            id={id}
            top={rowTop(row)}
            box
            fin={false}
            index={row}
            levels={levels}
            text={text}
          />
        ))}
        {(saltbaker.played || saltbaker.completed) && (
          <ChecklistRow
            id="chef_saltbaker"
            top={rowTop(5)}
            box={false}
            fin={false}
            index={0}
            levels={levels}
            text={text}
          />
        )}
      </>
    );
  } else if (tab === HELL_TAB) {
    body = (
      <>
        <ChecklistRow
          id="king_dice"
          top={ROW_TOP}
          box={false}
          fin
          index={0}
          levels={levels}
          text={text}
        />
        <div
          className="cup-list-grid"
          style={{ marginTop: `calc(var(--u) * ${spread * 4})` }}
        >
          {CUPHEAD_MINI_BOSSES.map((id) => {
            const level = levelOf(levels, id);
            return (
              <span key={id}>
                {level.played || level.completed ? text.level(id) : "?????"}
              </span>
            );
          })}
        </div>
        <ChecklistRow
          id="the_devil"
          top={HELL_DEVIL_TOP + spread * ROW_SPREAD}
          box={false}
          fin
          index={0}
          levels={levels}
          text={text}
        />
      </>
    );
  } else {
    const isle = CUPHEAD_ISLES[tab];
    const ids = [...isle.bosses, ...isle.runs];
    const boxed = ids.length - 2;
    body = ids.map((id, row) => (
      <ChecklistRow
        key={id}
        id={id}
        top={rowTop(row)}
        box={row < boxed}
        fin={false}
        index={row}
        levels={levels}
        text={text}
      />
    ));
  }

  return (
    <div className={cn("cup-list-pg", { "cup-list-pg--on": active })}>
      <div className="cup-list-tp0">
        <span className="cup-list-c1">{header}</span>
        <span className="cup-list-c2">{text.game("grade")}</span>
        <span className="cup-list-c3">{text.game("time")}</span>
      </div>
      {body}
    </div>
  );
}

const FIT_MAX_STEPS = 30;
const FIT_MIN_FONT_PX = 6;
const FIT_STEP_PX = 0.5;
const FIT_SPARE_PX = 4;

function fitNames(root: HTMLElement) {
  const nodes = root.querySelectorAll<HTMLElement>(
    ".cup-list-pg--on .cup-list-nm b, .cup-list-pg--on .cup-list-grid span"
  );
  nodes.forEach((node) => {
    node.style.fontSize = "";
    const isName = node.tagName === "B";
    const box = isName ? (node.parentElement ?? node) : node;
    let size = Number.parseFloat(getComputedStyle(node).fontSize);
    let guard = 0;
    const overflows = () =>
      isName
        ? node.offsetWidth > box.clientWidth - FIT_SPARE_PX
        : node.scrollWidth > node.clientWidth;
    while (guard++ < FIT_MAX_STEPS && size > FIT_MIN_FONT_PX && overflows()) {
      size -= FIT_STEP_PX;
      node.style.fontSize = `${size}px`;
    }
  });
}

function Checklist({ view }: Readonly<{ view: CupheadView }>) {
  const { art, text, data } = view;
  const seen = useCupheadSeen();
  const { levels } = readList(data);
  const [root, setRoot] = useState<HTMLDivElement | null>(null);

  const unlocked = unlockedTabs(levels);
  const hasDlc = hasDlcProgress(levels);
  const startOnDlc = hasDlc && unlocked === 4;

  const [tab, setTab] = useState(startOnDlc ? LAST_TAB : unlocked - 1);
  const [page, setPage] = useState(startOnDlc ? 1 : 0);

  const visible = hasDlc && page === 1 ? [1, 2, 3, 4] : [0, 1, 2, 3];

  useLayoutEffect(() => {
    if (root) fitNames(root);
  });

  useLayoutEffect(() => {
    if (!root) return;
    let frame = 0;
    const observer = new ResizeObserver(() => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => fitNames(root));
    });
    observer.observe(root);
    root
      .querySelectorAll(".cup-list-nm b")
      .forEach((name) => observer.observe(name));
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
    };
  }, [root]);

  const vars = {
    "--cl-te": cssUrl(art, "cl_te"),
    "--cl-grid": cssUrl(art, "cl_grid"),
    "--cl-box": cssUrl(art, "cl_box"),
    "--cl-ck": cssUrl(art, "cl_ck"),
    "--cl-star": cssUrl(art, "cl_star"),
    "--cl-arw": cssUrl(art, "cl_arw"),
    "--cl-arwr": cssUrl(art, "cl_arwr"),
  } as CSSProperties;

  const goPage = () => {
    if (page === 1) {
      setPage(0);
      setTab(Math.min(3, unlocked - 1));
    } else {
      setPage(1);
      setTab(LAST_TAB);
    }
  };

  return (
    <CupSheet art={art} spec={LIST_SPECS[listPaper(text)]}>
      {({ scale, extraX, extraY }) => (
        <div
          className={cn("cup-list", { "cup-list--seen": seen })}
          ref={setRoot}
          style={{
            ...vars,
            width: LIST_WIDTH + extraX,
            height: LIST_HEIGHT + extraY,
            left: -LIST_SPEC.crop[3] * scale,
            top: -LIST_SPEC.crop[0] * scale,
            transform: `scale(${scale})`,
          }}
        >
          {text.lang === "pt" && (
            <span className="cup-list-ttl">{text.game("clT")}</span>
          )}
          <div className="cup-list-tabs">
            {visible.map((id) => (
              <button
                key={id}
                type="button"
                className="cup-list-tab"
                aria-pressed={id === tab}
                disabled={id < 4 && id >= unlocked}
                onClick={() => setTab(id)}
              >
                {text.game(TAB_KEYS[id])}
              </button>
            ))}
          </div>
          {hasDlc && (
            <button
              type="button"
              className={cn(
                "cup-list-arw",
                page === 1 ? "cup-list-arw--l" : "cup-list-arw--r"
              )}
              aria-label={page === 1 ? "<" : ">"}
              onClick={goPage}
            />
          )}
          {TAB_KEYS.map((key, id) => (
            <ChecklistPage
              key={key}
              active={id === tab}
              tab={id}
              levels={levels}
              text={text}
              spread={Math.max(0, extraY) / ROW_SPREAD}
            />
          ))}
        </div>
      )}
    </CupSheet>
  );
}

interface BossTipProps {
  id: string;
  levels: CupheadLevels;
  text: CupheadText;
  contractOnly: boolean;
}

function BossTip({ id, levels, text, contractOnly }: Readonly<BossTipProps>) {
  const { t } = useTranslation("user_profile");
  const level = levelOf(levels, id);
  let sub: ReactNode;
  if (level.completed) {
    sub = (
      <>
        {text.game("grade")} <CupGrade grade={level.grade} /> ·{" "}
        {formatTime(level.timeMs)}
      </>
    );
  } else if (contractOnly) {
    sub = text.game("nocontract");
  } else {
    sub = t("widget_cup_not_beaten");
  }
  return (
    <span className="cup-tp">
      <b>{text.level(id)}</b>
      <em>{sub}</em>
      {level.completed && level.difficulty ? text.game(level.difficulty) : null}
    </span>
  );
}

function Wall({ view }: Readonly<{ view: CupheadView }>) {
  const { art, text, data } = view;
  const seen = useCupheadSeen();
  const { levels } = readList(data);
  const contracts = signedContracts(levels).length;

  return (
    <CupCard
      art={art}
      sheet="blank"
      design={[360, 290]}
      className={cn("cup-wall", { "cup-wall--seen": seen })}
    >
      <div className="cup-wall-head">
        <b>{text.game("contract")}</b>
        <span>
          {contracts}
          <small>/{CUPHEAD_CONTRACT_BOSSES.length}</small>
        </span>
      </div>
      <div className="cup-wall-grid">
        {CUPHEAD_CONTRACT_BOSSES.map((id, index) => {
          const signed = isContract(levelOf(levels, id));
          return (
            <button
              key={id}
              type="button"
              className="cup-tw cup-wall-c"
              style={{ "--i": index } as CSSProperties}
            >
              <CupMug art={art} id={id} off={!signed} />
              {signed && <span className="cup-wall-st">✓</span>}
              <BossTip id={id} levels={levels} text={text} contractOnly />
            </button>
          );
        })}
      </div>
      <div className="cup-wall-fin">
        {FINAL_BOSSES.map((id, index) => {
          const level = levelOf(levels, id);
          const high = level.completed && gradeRank(level.grade) >= A_MINUS;
          return (
            <button
              key={id}
              type="button"
              className="cup-tw cup-wall-c"
              style={{ "--i": 17 + index } as CSSProperties}
            >
              <CupMug art={art} id={id} off={!level.completed} />
              <span>
                <span className={cn("cup-wall-g", { "cup-wall-g--a": high })}>
                  {level.completed && level.grade ? (
                    <CupGrade grade={level.grade} />
                  ) : (
                    ""
                  )}
                </span>
                <span className="cup-label">{text.level(id)}</span>
              </span>
              <BossTip
                id={id}
                levels={levels}
                text={text}
                contractOnly={false}
              />
            </button>
          );
        })}
      </div>
    </CupCard>
  );
}

function Mini({ view }: Readonly<{ view: CupheadView }>) {
  const { art, text, data } = view;
  const { levels } = readList(data);
  const signed = signedContracts(levels);
  const last = signed.at(-1);

  return (
    <CupMini
      art={art}
      media={
        <span className="cup-list-mini">
          <CupMug
            art={art}
            id={last ?? CUPHEAD_CONTRACT_BOSSES[0]}
            off={!last}
          />
          {last && <span className="cup-wall-st">✓</span>}
        </span>
      }
      value={signed.length}
      total={CUPHEAD_CONTRACT_BOSSES.length}
      caption={text.game("contract")}
      tip={
        <span className="cup-tp">
          <b>{text.game("contract")}</b>
          {CUPHEAD_ISLES.slice(0, 3).map((isle) => (
            <Fragment key={isle.id}>
              {text.game(isle.world)}:{" "}
              {isle.bosses.filter((id) => signed.includes(id)).length}/
              {isle.bosses.length}
              <br />
            </Fragment>
          ))}
        </span>
      }
    />
  );
}

function CupListView(view: Readonly<CupheadView>) {
  const { size } = view;
  if (size.h >= 3) return <Checklist view={view} />;
  if (size.w >= 2) return <Wall view={view} />;
  return <Mini view={view} />;
}

export function CupListWidget(props: Readonly<WidgetProps>) {
  return (
    <CupheadWidget
      {...props}
      type="g_cup_list"
      render={(view) => <CupListView {...view} />}
    />
  );
}
