import { useMemo, useState } from "react";
import cn from "classnames";
import { createBmwWidget, Pane, type CardProps } from "./bmw-widget";
import { Background, CountText, Fit, Mid, usePicks } from "./bmw-parts";
import { list, useBmw } from "./bmw-view";
import { talentModel, type TalentModel } from "./bmw-talent-model";
import { TalentInfo, TalentTree } from "./bmw-talent-tree";
import { TalentHub, type Hub } from "./bmw-talent-hub";

interface TalentDesign {
  x?: number;
  fz?: number;
  tw?: number;
  th?: number;
  det?: [number, number, number, number];
  hz?: number;
  hub?: Hub;
  count?: number;
}

const SPELL_KIND = [0, 0, 51, 52, 53, 50];

function CountCard({
  model,
  v,
}: Readonly<{ model: TalentModel; v: CardProps<TalentDesign>["v"] }>) {
  const view = useBmw();
  const got = model.trees.reduce((sum, tree) => sum + model.learned(tree), 0);
  const all = model.trees.reduce(
    (sum, tree) => sum + model.idsOf(tree).length,
    0
  );
  const size = v.tall ? 1.6 : 1;
  const x = v.tall ? v.w / 2 : v.w - 88;
  const y = v.tall ? (v.h + 100) / 2 : v.h / 2;
  const k = (206 * size) / 512;
  const z = 1100 * k;
  return (
    <Pane>
      {got < all ? (
        <Mid n="core" x={x} y={y} w={206 * size} />
      ) : (
        <>
          <Mid n="hbs1" x={x} y={y} w={1024 * k} />
          <i
            className="bmw-gx bmw-hl2"
            style={{
              left: x - z / 2,
              top: y - z / 2,
              width: z,
              height: z,
              backgroundImage: "var(--fx-hb1)",
            }}
          />
        </>
      )}
      <CountText
        title={view.t("widget_bmw_talents_count")}
        value={got}
        total={all}
      />
    </Pane>
  );
}

function TreeScreen({
  model,
  v,
  initial,
  onBack,
}: Readonly<{
  model: TalentModel;
  v: CardProps<TalentDesign>["v"];
  initial: number;
  onBack: (tab: number) => void;
}>) {
  const view = useBmw();
  const { x = 14, fz = 15, tw = 600, th = 480, det = [636, 54, 210, 466] } = v;
  const russian = view.language.startsWith("ru");
  const narrow = russian && Boolean(v.hz);
  let tabSize = fz;
  if (russian) tabSize = narrow ? 13 : 15.5;
  const tabs = usePicks<number>(initial);
  const tab = tabs.selected;
  const columns = model.columns(tab);
  const first = model.firstKey(columns);
  const [node, setNode] = useState<{
    tab: number;
    key: string;
    popped: string | null;
  }>({ tab, key: first, popped: null });
  const kept =
    node.tab === tab &&
    columns.some(
      (column) =>
        `c${column.id}` === node.key ||
        column.nodes.some(([id]) => String(id) === node.key)
    );
  const key = kept ? node.key : first;
  const popped = kept ? node.popped : null;
  const known = (i: number) =>
    [...model.known].some(
      (id) => Math.floor(id / 100) === SPELL_KIND[i] && view.has(`hu${id}`)
    );

  return (
    <Pane>
      <div
        className={cn("bmw-tabs", { "bmw-tight": narrow })}
        style={{ left: x, top: 9, width: v.w - 2 * x, fontSize: tabSize }}
      >
        <button
          type="button"
          className="bmw-back"
          aria-label={view.t("widget_bmw_talents_count")}
          onClick={() => onBack(tab)}
        >
          <img src={view.url("spk")} alt="" />
        </button>
        {model.trees.map((tree, i) =>
          i > 1 && !known(i) ? (
            <button
              key={tree.n[0]}
              type="button"
              className="bmw-tab bmw-lock"
              disabled
              aria-label={view.T(tree.n)}
            >
              <Mid n="tlk" x={24} y={16} w={fz * 6.4} />
            </button>
          ) : (
            <button
              key={tree.n[0]}
              type="button"
              className={cn("bmw-tab", { pk: tabs.popped === i })}
              aria-pressed={i === tab}
              onClick={() => tabs.pick(i)}
            >
              <Fit n="navck" className="bmw-on" />
              <span>{view.T(tree.n)}</span>
              <b>
                {model.learned(tree)}/{model.idsOf(tree).length}
              </b>
            </button>
          )
        )}
      </div>
      <div
        key={tab}
        className="bmw-hold bmw-tree in"
        style={{ left: x, top: 48, width: tw, height: th }}
      >
        <TalentTree
          model={model}
          tab={tab}
          width={tw}
          height={th}
          selected={key}
          popped={popped}
          onPick={(next) =>
            next !== key && setNode({ tab, key: next, popped: next })
          }
        />
      </div>
      <TalentInfo model={model} tab={tab} selected={key} box={det} />
    </Pane>
  );
}

function TalentsCard({ data, v }: Readonly<CardProps<TalentDesign>>) {
  const view = useBmw();
  const model = useMemo(
    () => talentModel(view.tables, data),
    [view.tables, data]
  );
  const [open, setOpen] = useState<number | null>(null);
  const [returned, setReturned] = useState<number | null>(null);

  if (v.count) {
    return (
      <>
        <Background n="bg_talent" />
        <CountCard model={model} v={v} />
      </>
    );
  }
  return (
    <>
      <Background n="bg_talent" />
      {open === null ? (
        <Pane>
          <TalentHub
            model={model}
            v={v}
            hub={v.hub!}
            hz={v.hz}
            returned={returned}
            onOpen={setOpen}
          />
        </Pane>
      ) : (
        <TreeScreen
          model={model}
          v={v}
          initial={open}
          onBack={(tab) => {
            setReturned(tab);
            setOpen(null);
          }}
        />
      )}
    </>
  );
}

export const BmwTalentsWidget = createBmwWidget<TalentDesign>({
  type: "g_bmw_talents",
  variants: {
    "4x3": {
      w: 1152,
      h: 536,
      x: 20,
      fz: 16.5,
      tw: 838,
      th: 480,
      det: [886, 54, 246, 466],
      hub: [
        0.372,
        574,
        154,
        [
          [225, 70, 346, 449, 430],
          [927, 70, 346, 449, 430],
        ],
      ],
    },
    "3x3": {
      w: 860,
      h: 536,
      x: 14,
      fz: 14.5,
      tw: 604,
      th: 480,
      det: [636, 54, 210, 466],
      hz: 14.5,
      hub: [
        0.34,
        430,
        108,
        [
          [215, 216, 374, 470, 408],
          [645, 216, 374, 470, 408],
        ],
      ],
    },
    "1x1": { w: 276, h: 168, count: 1 },
  },
  tall: (height) => ({ w: 400, h: height, tall: true, count: 1 }),
  empty: {
    icon: "core",
    title: "widget_bmw_talents_empty",
    hint: "widget_bmw_talents_empty_hint",
    background: "bg_talent",
  },
  isEmpty: (data) => list(data.talents).length === 0,
  Card: TalentsCard,
});
