import {
  Fragment,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";
import cn from "classnames";
import { useTranslation } from "react-i18next";
import type { WidgetProps } from "../widget-props";
import type { GameArt } from "../slot-game/game-art";
import { readList } from "./cuphead-data";
import {
  CUPHEAD_CONTRACT_BOSSES,
  CUPHEAD_DLC_ISLE,
  CUPHEAD_GRADE_LABEL,
  CUPHEAD_ISLES,
  CUPHEAD_MINI_BOSSES,
  formatTime,
  gradeRank,
  isContract,
  levelOf,
} from "./cuphead-tables";
import type { CupheadLevel, CupheadLevels } from "./cuphead-types";
import type { CupheadText } from "./cuphead-text";
import {
  CupheadWidget,
  useCupheadSeen,
  type CupheadView,
} from "./cuphead-widget";
import "./cuphead-list.scss";

const ROW_TOP = 283;
const ROW_STEP = 35.3;
const FULL_PAGE_ROWS = 7;
const LAST_ROW_TOP = ROW_TOP + ROW_STEP * (FULL_PAGE_ROWS - 1);

const rowStep = (rows: number) =>
  rows > FULL_PAGE_ROWS ? (LAST_ROW_TOP - ROW_TOP) / (rows - 1) : ROW_STEP;
const HELL_DEVIL_TOP = 426;
const FILL_PLACEHOLDER = ". ".repeat(40);
const A_MINUS = gradeRank("a_minus");
const LAST_TAB = 4;
const HELL_TAB = 3;
const TAB_KEYS = ["CL1", "CL2", "CL3", "CLF", "CLD"];

const cssUrl = (art: GameArt, id: string) => `url("${art.src(id) ?? ""}")`;

const gradeLabel = (level: CupheadLevel) =>
  level.grade ? CUPHEAD_GRADE_LABEL[level.grade] : "–";

const clock = (ms: number | null) => {
  if (!ms) return "–";
  const seconds = Math.floor(ms / 1000);
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
};

const allCompleted = (levels: CupheadLevels, keys: readonly string[]) =>
  keys.every((key) => levelOf(levels, key).completed);

const unlockedTabs = (levels: CupheadLevels) => {
  if (!allCompleted(levels, CUPHEAD_ISLES[0].bosses)) return 1;
  if (!allCompleted(levels, CUPHEAD_ISLES[1].bosses)) return 2;
  if (!allCompleted(levels, CUPHEAD_ISLES[2].bosses)) return 3;
  return 4;
};

interface MugProps {
  art: GameArt;
  id: string;
  off?: boolean;
}

function Mug({ art, id, off = false }: Readonly<MugProps>) {
  const src = art.src(`m/${id}`);
  if (!src) return <span className="cup-list-mug" aria-hidden="true" />;
  return (
    <img
      className={cn("cup-list-mug", { "cup-list-mug--off": off })}
      src={src}
      alt=""
      draggable={false}
    />
  );
}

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
        {level.completed && level.grade ? gradeLabel(level) : "?"}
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
}

function ChecklistPage({ active, tab, levels, text }: Readonly<PageProps>) {
  let header: ReactNode = text.game("contract");
  if (tab === HELL_TAB) header = text.game("nocontract");
  else if (tab === LAST_TAB) header = "";

  let body: ReactNode;
  if (tab === LAST_TAB) {
    const saltbaker = levelOf(levels, "chef_saltbaker");
    body = (
      <>
        {CUPHEAD_DLC_ISLE.bosses.slice(0, 5).map((id, row) => (
          <ChecklistRow
            key={id}
            id={id}
            top={ROW_TOP + ROW_STEP * row}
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
            top={ROW_TOP + ROW_STEP * 5}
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
        <div className="cup-list-grid">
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
          top={HELL_DEVIL_TOP}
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
    const step = rowStep(ids.length);
    body = ids.map((id, row) => (
      <ChecklistRow
        key={id}
        id={id}
        top={ROW_TOP + step * row}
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
  const ref = useRef<HTMLDivElement>(null);

  const unlocked = unlockedTabs(levels);
  const hasDlc = CUPHEAD_DLC_ISLE.bosses.some((id) => {
    const level = levelOf(levels, id);
    return level.played || level.completed;
  });
  const startOnDlc = hasDlc && unlocked === 4;

  const [tab, setTab] = useState(startOnDlc ? LAST_TAB : unlocked - 1);
  const [page, setPage] = useState(startOnDlc ? 1 : 0);

  const visible = hasDlc && page === 1 ? [1, 2, 3, 4] : [0, 1, 2, 3];

  useLayoutEffect(() => {
    const root = ref.current;
    if (!root) return;
    fitNames(root);
    let cancelled = false;
    void document.fonts?.ready.then(() => {
      if (!cancelled && ref.current) fitNames(ref.current);
    });
    return () => {
      cancelled = true;
    };
  }, [tab, page, levels, text.lang]);

  const background = cssUrl(art, text.lang === "pt" ? "cl_bg0" : "cl_bg");
  const vars = {
    "--cl-bg": background,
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
    <div className={cn("cup-list", { "cup-list--seen": seen })} ref={ref}>
      <div className="cup-list-card" style={vars}>
        <span className="cup-list-bg" />
        <span className="cup-list-bgb" />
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
          />
        ))}
      </div>
    </div>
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
  let sub: string;
  if (level.completed) {
    sub = `${text.game("grade")} ${gradeLabel(level)} · ${formatTime(level.timeMs)}`;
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
  const { levels, contracts } = readList(data);
  const signed = CUPHEAD_CONTRACT_BOSSES.filter((id) =>
    isContract(levelOf(levels, id))
  ).length;
  const count = Math.max(contracts, signed);

  return (
    <div className={cn("cup-wall", { "cup-wall--seen": seen })}>
      <div className="cup-wall-head">
        <b>{text.game("contract")}</b>
        <span>
          {count}
          <small>/{CUPHEAD_CONTRACT_BOSSES.length}</small>
        </span>
      </div>
      <div className="cup-wall-grid">
        {CUPHEAD_CONTRACT_BOSSES.map((id, index) => {
          const level = levelOf(levels, id);
          const signedHere = isContract(level);
          return (
            <button
              key={id}
              type="button"
              className="cup-tw cup-wall-c"
              style={{ "--i": index } as CSSProperties}
            >
              <Mug art={art} id={id} off={!signedHere} />
              {signedHere && <span className="cup-wall-st">✓</span>}
              <BossTip
                id={id}
                levels={levels}
                text={text}
                contractOnly={level.played || level.completed}
              />
            </button>
          );
        })}
      </div>
      <div className="cup-wall-fin">
        {["king_dice", "the_devil"].map((id, index) => {
          const level = levelOf(levels, id);
          const high = level.completed && gradeRank(level.grade) >= A_MINUS;
          return (
            <button
              key={id}
              type="button"
              className="cup-tw cup-wall-c cup-wall-c--fin"
              style={{ "--i": 17 + index } as CSSProperties}
            >
              <Mug art={art} id={id} off={!level.completed} />
              <span className={cn("cup-wall-g", { "cup-wall-g--a": high })}>
                {level.completed && level.grade ? gradeLabel(level) : ""}
              </span>
              <span className="cup-wall-lb">{text.level(id)}</span>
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
    </div>
  );
}

function Mini({ view }: Readonly<{ view: CupheadView }>) {
  const { t } = useTranslation("user_profile");
  const { art, text, data } = view;
  const seen = useCupheadSeen();
  const { levels, contracts } = readList(data);
  const signedIds = CUPHEAD_CONTRACT_BOSSES.filter((id) =>
    isContract(levelOf(levels, id))
  );
  const count = Math.max(contracts, signedIds.length);
  const shown = [
    ...signedIds,
    ...CUPHEAD_CONTRACT_BOSSES.filter((id) => !signedIds.includes(id)),
  ].slice(0, 5);

  const lines = CUPHEAD_ISLES.slice(0, 3).map((isle) => {
    const done = isle.bosses.filter((id) =>
      isContract(levelOf(levels, id))
    ).length;
    return `${text.game(isle.world)}: ${done}/${isle.bosses.length}`;
  });
  const finals = ["king_dice", "the_devil"].map((id) => {
    const level = levelOf(levels, id);
    const state = level.completed
      ? gradeLabel(level)
      : t("widget_cup_not_beaten");
    return `${text.level(id)}: ${state}`;
  });

  return (
    <button
      type="button"
      className={cn("cup-tw cup-mini", { "cup-mini--seen": seen })}
    >
      <span className="cup-mini-lb">{text.game("contract")}</span>
      <span className="cup-mini-n">
        {count}
        <small>/{CUPHEAD_CONTRACT_BOSSES.length}</small>
      </span>
      <span className="cup-mini-row">
        {shown.map((id, index) => (
          <span
            key={id}
            className="cup-mini-m"
            style={{ "--i": index } as CSSProperties}
          >
            <Mug art={art} id={id} off={!signedIds.includes(id)} />
          </span>
        ))}
      </span>
      <span className="cup-tp">
        <b>{text.game("contract")}</b>
        <em>
          {count}/{CUPHEAD_CONTRACT_BOSSES.length}
        </em>
        {[...lines, ...finals].map((line) => (
          <Fragment key={line}>
            {line}
            <br />
          </Fragment>
        ))}
      </span>
    </button>
  );
}

function CupListView(view: Readonly<CupheadView>) {
  const { size } = view;
  let body: ReactNode;
  if (size.h >= 3) body = <Checklist view={view} />;
  else if (size.w >= 2) body = <Wall view={view} />;
  else body = <Mini view={view} />;
  return (
    <div className="cup-list-root" data-size={`${size.w}x${size.h}`}>
      {body}
    </div>
  );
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
