import { list, num, record } from "./bmw-view";
import type { BmwTables, Tree, TreeColumn } from "./bmw-types";

const CORE: Record<number, string> = {
  100501: "ra",
  100503: "rb",
  100505: "rc",
};
const CORE_X = -334;
const FORMS_TREE = 5;
const FORM_FIRST = 301101;
const FORM_ROW = 5;
const SPAN = [2212, 0, 2212, 1754, 1754, 0];
const ADVANCED: Record<number, number> = {
  5907: -933,
  5908: -497,
  5909: 111,
  5910: 723,
};
const STANCE_UNLOCK: Record<number, string> = {
  5909: "pillarStance",
  5910: "thrustStance",
};
const SPARK_CAP = 99;

export const coreArt = (id: number) => CORE[id];

export const isSpellColumn = (id: number) => id >= 5000 && id < 5400;

const treesOf = (tables: BmwTables): Tree[] =>
  tables.trees.map((tree, index) => {
    if (index === FORMS_TREE) {
      const [first] = tree.cols;
      const forms = Array.from(
        { length: 10 },
        (_, j): [number, number, number] => [
          FORM_FIRST + j,
          ((j % FORM_ROW) - 2) * 300,
          460 + (j > 4 ? 1 : 0) * 330,
        ]
      );
      return {
        ...tree,
        cols: [{ ...first, nodes: [...first.nodes, ...forms] }],
      };
    }
    return {
      ...tree,
      cols: tree.cols.map((column) => ({
        ...column,
        nodes: column.nodes.map(([id, x, y]): [number, number, number] =>
          CORE[id] ? [id, CORE_X, y] : [id, x, y]
        ),
      })),
    };
  });

export interface NodeState {
  big: number;
  need: number;
  level: number;
  max: number;
  cost: number;
  spell: number;
  shut: boolean;
  can: boolean;
}

const SPELL_KIND = [0, 0, 51, 52, 53, 50];

export function talentModel(tables: BmwTables, data: Record<string, unknown>) {
  const has = new Map(
    list<{ id: number; level?: number }>(data.talents).map((talent) => [
      talent.id,
      num(talent.level) || 1,
    ])
  );
  const known = new Set(list<{ id: number }>(data.spells).map((s) => s.id));
  const points = num(record(data.sparks).unspent);
  const level = num(data.level);
  const unlocks = record(data.unlocks);
  const trees = treesOf(tables);
  const equipped = list<number>(record(data.loadout).spells);

  const taught = new Set([
    ...Object.values(tables.tx.t).map((node) => node[4]),
    ...trees.flatMap((tree) => tree.cols.map((column) => column.id)),
  ]);
  const spellsOf = (tab: number, ids: Iterable<number>) =>
    [...ids].filter(
      (id) => Math.floor(id / 100) === SPELL_KIND[tab] && taught.has(id)
    );

  const idsOf = (tree: Tree) =>
    tree.cols.flatMap((column) => column.nodes.map(([id]) => id));
  const learned = (tree: Tree) =>
    idsOf(tree).filter((id) => has.has(id)).length;

  const state = (id: number): NodeState => {
    const [big, need, cost, before, spell] = tables.tx.t[id] ?? [
      0,
      0,
      [],
      [],
      0,
    ];
    const current = has.get(id) ?? 0;
    const max = tables.tal[id]?.m ?? 1;
    const price = cost[current] ?? 0;
    const open =
      level >= need &&
      (!before.length || before.some((node) => has.has(node))) &&
      (!isSpellColumn(spell) || known.has(spell));
    return {
      big,
      need,
      level: current,
      max,
      cost: price,
      spell,
      shut: level < need && !current,
      can: Boolean(price) && current < max && open && points >= price,
    };
  };

  const formsOf = (column: TreeColumn): TreeColumn => {
    const forms = column.nodes.filter(
      ([id]) =>
        id >= FORM_FIRST &&
        (known.has(tables.tx.t[id]?.[4] ?? -1) || has.has(id))
    );
    const rows = Math.ceil(forms.length / FORM_ROW);
    return {
      ...column,
      nodes: [
        ...column.nodes.filter(([id]) => id < FORM_FIRST),
        ...forms.map(([id], index): [number, number, number] => {
          const row = Math.floor(index / FORM_ROW);
          const wide = Math.min(FORM_ROW, forms.length - row * FORM_ROW);
          return [
            id,
            ((index % FORM_ROW) - (wide - 1) / 2) * 300,
            (rows > 1 ? 460 : 620) + row * 330,
          ];
        }),
      ],
    };
  };

  const columns = (tab: number): TreeColumn[] => {
    if (tab === FORMS_TREE) return trees[FORMS_TREE].cols.map(formsOf);
    const all = trees[tab].cols;
    const shown = all.filter(
      (column) =>
        (isSpellColumn(column.id)
          ? known.has(column.id)
          : unlocks[STANCE_UNLOCK[column.id]] !== false) ||
        column.nodes.some(([id]) => has.has(id))
    );
    return shown.length ? shown : all;
  };

  const offsets = (tab: number, shown: TreeColumn[]) =>
    shown.map((column, index) => {
      if (tab === 1) return ADVANCED[column.id];
      return SPAN[tab]
        ? (SPAN[tab] / shown.length) * (index + 0.5) - SPAN[tab] / 2
        : 0;
    });

  const firstKey = (shown: TreeColumn[]) => {
    const titled = shown.find((column) => column.n);
    if (titled) return `c${titled.id}`;
    const nodes = shown[0].nodes;
    return String((nodes.find(([id]) => has.has(id)) ?? nodes[0])[0]);
  };

  const spent = (tree: Tree): [number, number] =>
    idsOf(tree).reduce<[number, number]>(
      ([used, total], id) => {
        const [, , cost = [], , spell] = tables.tx.t[id] ?? [0, 0, [], [], 0];
        const upTo = (n: number) => cost.slice(0, n).reduce((a, b) => a + b, 0);
        const locked =
          (isSpellColumn(spell) && !known.has(spell)) ||
          (unlocks[STANCE_UNLOCK[spell]] === false && !has.has(id));
        return locked
          ? [used, total]
          : [used + upTo(has.get(id) ?? 0), total + upTo(SPARK_CAP)];
      },
      [0, 0]
    );

  return {
    trees,
    has,
    known,
    points,
    level,
    equipped,
    idsOf,
    spellsOf,
    learned,
    state,
    columns,
    offsets,
    firstKey,
    spent,
  };
}

export type TalentModel = ReturnType<typeof talentModel>;
