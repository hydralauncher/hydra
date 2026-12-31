import cn from "classnames";
import { Mid, Pic, ScrollBox, Fit } from "./bmw-parts";
import { paragraphsOf, useBmw } from "./bmw-view";
import {
  coreArt,
  isSpellColumn,
  type NodeState,
  type TalentModel,
} from "./bmw-talent-model";

const NODE_SIZE = [122, 150, 186];
const FORMS_TAB = 5;
const MIN_TARGET_PX = 26;
const MAX_TREE_SCALE = 0.42;

const sheet = (name: string, x: number, y: number, size: number) => ({
  left: x - size / 2,
  top: y - size / 2,
  width: size,
  height: size,
  backgroundImage: `var(--fx-${name})`,
});

function Glow({
  name,
  at,
  size,
  className,
}: Readonly<{ name: string; at: number; size: number; className: string }>) {
  return (
    <i className={cn("bmw-gx", className)} style={sheet(name, at, at, size)} />
  );
}

function Steps({
  s,
  form,
  c,
  u,
  f,
}: Readonly<{
  s: NodeState;
  form: boolean;
  c: number;
  u: number;
  f: number;
}>) {
  if (form) {
    return (
      <svg
        className="bmw-p"
        aria-hidden="true"
        viewBox="-60 -8 120 16"
        style={{
          left: c - 60 * u,
          top: -20 * u,
          width: 120 * u,
          height: 16 * u,
        }}
      >
        {Array.from({ length: s.max }, (_, index) => (
          <circle
            key={index}
            cx={(index - (s.max - 1) / 2) * 20}
            r="7"
            fill={index < s.level ? "#ffef9a" : "#050404"}
          />
        ))}
      </svg>
    );
  }
  const x = c + (f ? 64 : 50) * u;
  const y = c + (f ? 52 : 40) * u;
  return (
    <>
      <Mid n={`td${s.max}`} x={x} y={y} w={128 * u} />
      {s.level ? (
        <Mid n={`tl${Math.min(6, s.level)}`} x={x} y={y} w={128 * u} />
      ) : null}
    </>
  );
}

function Face({
  id,
  s,
  form,
  c,
  u,
  f,
  size,
  q,
}: Readonly<{
  id: number;
  s: NodeState;
  form: boolean;
  c: number;
  u: number;
  f: number;
  size: number;
  q: number;
}>) {
  const plainIcon = f ? 120 : 112;
  const iconSize = form ? size * 0.82 : plainIcon * u;
  return (
    <>
      <Mid n={`tn${f}`} x={c} y={c} w={q} className="bmw-f" />
      {s.can && (
        <>
          <Glow
            name={`cn${"abc"[f]}`}
            at={c}
            size={form ? 270 * u : q}
            className="bmw-cn"
          />
          <Glow
            name="cnr"
            at={c}
            size={(form ? 512 : 400) * u}
            className="bmw-cnr"
          />
        </>
      )}
      <Glow name={`fl${f}`} at={c} size={q} className="bmw-fl" />
      {s.shut ? (
        <span className="bmw-lk" style={{ fontSize: Math.max(12, 46 * u) }}>
          {s.need}
        </span>
      ) : (
        <Mid
          n={form ? `i${s.spell}` : `t${id}`}
          x={c}
          y={c}
          w={iconSize}
          className="bmw-gl"
        />
      )}
      {s.shut && <Mid n="tlk" x={c} y={c} w={q} />}
    </>
  );
}

function Node({
  model,
  id,
  x,
  y,
  k,
  selected,
  popped,
  onPick,
}: Readonly<{
  model: TalentModel;
  id: number;
  x: number;
  y: number;
  k: number;
  selected: boolean;
  popped: boolean;
  onPick: () => void;
}>) {
  const view = useBmw();
  const talent = view.tables.tal[id];
  const s = model.state(id);
  const core = coreArt(id);
  const form = id > 301100;
  const f = form ? 2 : s.big;
  const base = core ? 200 : NODE_SIZE[f];
  const size = Math.max(MIN_TARGET_PX, base * k);
  const q = (256 * size) / base;
  const c = size / 2;
  const u = size / base;
  const plainRipple = form ? 480 : 300;
  const ripple = (core ? 360 : plainRipple) * u;
  const name = view.T(talent?.n);
  return (
    <button
      type="button"
      className={cn("bmw-nd", { got: s.level, can: s.can, pk: popped })}
      aria-pressed={selected}
      aria-label={s.max > 1 ? `${name}, ${s.level} / ${s.max}` : name}
      style={{ left: x - c, top: y - c, width: size, height: size }}
      onClick={onPick}
    >
      <span className="bmw-fr">
        {core ? (
          <Mid n={core} x={c} y={c} w={size * 1.6} className="bmw-f" />
        ) : (
          <Face id={id} s={s} form={form} c={c} u={u} f={f} size={size} q={q} />
        )}
        {s.max >= 2 && <Steps s={s} form={form} c={c} u={u} f={f} />}
      </span>
      <span
        className="bmw-rp"
        style={{
          left: c - ripple / 2,
          top: c - ripple / 2,
          width: ripple,
          height: ripple,
        }}
      >
        <i
          className="bmw-gx"
          style={{ backgroundImage: `var(--fx-rg${s.level ? "l" : "n"})` }}
        />
      </span>
    </button>
  );
}

export function TalentTree({
  model,
  tab,
  width,
  height,
  selected,
  popped,
  onPick,
}: Readonly<{
  model: TalentModel;
  tab: number;
  width: number;
  height: number;
  selected: string;
  popped: string | null;
  onPick: (key: string) => void;
}>) {
  const view = useBmw();
  const shown = model.columns(tab);
  const at = model.offsets(tab, shown);
  const xs = shown.flatMap((column, i) =>
    column.nodes.map((n) => n[1] + at[i])
  );
  const titled = shown.some((column) => column.n);
  const ys = shown.flatMap((column) => column.nodes.map((n) => n[2]));
  const y0 = titled ? 0 : Math.min(...ys) - 140;
  const y1 = Math.max(...ys) + 120;
  const x0 = Math.min(...xs) - 130;
  const x1 = Math.max(...xs) + 160;
  const k = Math.min(width / (x1 - x0), height / (y1 - y0), MAX_TREE_SCALE);
  const ox = width / 2 - ((x0 + x1) / 2) * k;
  const oy = (height - (y1 - y0) * k) / 2 - y0 * k;

  return (
    <>
      {shown.map((column, i) => {
        const cx = ox + at[i] * k;
        const key = `c${column.id}`;
        const th = Math.max(MIN_TARGET_PX, 84 * k);
        const tw = 620 * k;
        const spell = isSpellColumn(column.id);
        const aimed =
          key === selected ||
          column.nodes.some(([id]) => String(id) === selected) ||
          (!titled && i === 0);
        return (
          <div key={column.id} className={cn("bmw-cg", { aim: aimed })}>
            {column.n && (
              <Mid
                n="thl"
                x={cx}
                y={oy + 800 * k}
                w={1000 * k}
                h={1750 * k}
                className="bmw-hl"
              />
            )}
            <svg
              className="bmw-p"
              style={{ left: 0, top: 0, width, height }}
              aria-hidden="true"
            >
              <g transform={`translate(${cx} ${oy}) scale(${k})`}>
                {column.lines.map(([from, to, path]) => (
                  <path
                    key={path}
                    d={path}
                    className={
                      model.has.has(from) && model.has.has(to)
                        ? "lit"
                        : undefined
                    }
                  />
                ))}
              </g>
            </svg>
            {column.n && (
              <>
                <button
                  type="button"
                  className={cn("bmw-cl", { pk: popped === key })}
                  aria-pressed={key === selected}
                  style={{
                    left: cx - tw / 2,
                    top: oy + 44 * k - th / 2,
                    width: tw,
                    height: th,
                    fontSize: Math.max(13, 47 * k),
                  }}
                  onClick={() => onPick(key)}
                >
                  <Mid
                    n="ttl"
                    x={tw / 2}
                    y={th / 2 + 18 * k}
                    w={250 * k}
                    h={62 * k}
                    className="bmw-ul"
                  />
                  <Mid
                    n="ttd"
                    x={tw / 2}
                    y={th / 2 + 36 * k}
                    w={16 * k}
                    className="bmw-ul"
                  />
                  <span className="bmw-on bmw-fill">
                    <Mid n="ttb" x={tw / 2} y={th / 2} w={tw} h={th} />
                  </span>
                  <span
                    className="bmw-rp"
                    style={{
                      left: tw / 2 - 180 * k,
                      top: th / 2 + (spell ? 104 : 0) * k - 180 * k,
                      width: 360 * k,
                      height: 360 * k,
                    }}
                  >
                    <i
                      className="bmw-gx"
                      style={{ backgroundImage: "var(--fx-rgt)" }}
                    />
                  </span>
                  <span>{view.T(column.n)}</span>
                </button>
                {spell && (
                  <Mid
                    n={`i${column.id}`}
                    x={cx}
                    y={oy + 148 * k}
                    w={92 * k}
                    className={
                      model.known.has(column.id) ? "bmw-gl" : "bmw-dim"
                    }
                  />
                )}
              </>
            )}
            {column.nodes.map(([id, x, y]) => (
              <Node
                key={id}
                model={model}
                id={id}
                x={cx + x * k}
                y={oy + y * k}
                k={k}
                selected={selected === String(id)}
                popped={popped === String(id)}
                onPick={() => onPick(String(id))}
              />
            ))}
          </div>
        );
      })}
    </>
  );
}

export function TalentInfo({
  model,
  tab,
  selected,
  box,
}: Readonly<{
  model: TalentModel;
  tab: number;
  selected: string;
  box: [number, number, number, number];
}>) {
  const view = useBmw();
  const [x, y, w, h] = box;
  const isColumn = selected.startsWith("c");
  const id = Number(selected.replace("c", ""));
  const talent = view.tables.tal[id];
  const s = isColumn ? null : model.state(id);
  const title = view.T(
    isColumn ? model.columns(tab).find((c) => c.id === id)?.n : talent?.n
  );
  const described = talent?.d ?? [];
  const cost = view.tables.tx.s[id];
  const got = isColumn
    ? !isSpellColumn(id) || model.known.has(id)
    : Boolean(s!.level);
  const text = isColumn
    ? view.T(view.tables.tx.cd[id])
    : view.T(
        described[Math.min(Math.max(s!.level || 1, 1), described.length) - 1] ??
          undefined
      );
  const picture = !isColumn && (s!.spell === 5913 || tab === FORMS_TAB);
  const pictureName = view.has(`tf${s?.spell}`) ? `tf${s?.spell}` : "tpic";
  const amount = (value: number | undefined, unit: string) =>
    value ? `${value}${unit}` : "--";
  const status = () => {
    if (got) return view.cw("awk");
    if (s?.can) return view.t("widget_bmw_ready");
    return view.cw("noawk");
  };
  let titleSize = 19;
  if (title.length > 24) titleSize = 15;
  else if (title.length > 19) titleSize = 17;

  return (
    <div
      key={`${tab}:${selected}`}
      className="bmw-td"
      style={{ left: x, top: y, width: w, height: h }}
    >
      <Pic n="detbg" x={-w * 0.16} y={0} w={w * 1.32} h={h * 1.08} />
      <Pic n="dtb" x={-26} y={-2} w={w + 80} h={40} />
      <h3 style={{ fontSize: titleSize }}>{title}</h3>
      {picture && view.has(pictureName) && (
        <img
          className="bmw-big1"
          src={view.url(pictureName)}
          alt=""
          draggable={false}
        />
      )}
      {isColumn && (
        <div className="bmw-mt">
          <span>{view.cw("act")}</span>
          <i />
          <span>
            <img src={view.url("tcd")} alt={view.t("widget_bmw_cooldown")} />
            {amount(cost?.[0], view.w("secs"))}
          </span>
          <i />
          <span>
            <img src={view.url("tmp")} alt="" />
            {amount(cost?.[1], view.w("pts"))}
          </span>
        </div>
      )}
      <ScrollBox className="bmw-db" tabIndex={0} resetKey={selected}>
        <p>{paragraphsOf([text])}</p>
      </ScrollBox>
      {s && s.level < s.max && s.cost ? (
        <>
          {s.need > model.level && (
            <div className="bmw-sr bad">
              <span>{view.w("level")}</span>
              <b>
                {model.level} / {s.need}
              </b>
            </div>
          )}
          <div className={cn("bmw-sr", { bad: model.points < s.cost })}>
            <img src={view.url("spk")} alt="" />
            <span>{view.cw("spk")}</span>
            <b>
              {model.points} / {s.cost}
            </b>
          </div>
        </>
      ) : null}
      <div className={cn("bmw-sb", { bad: !got && !s?.can })}>
        <Fit n="ctd" />
        <span>{status()}</span>
      </div>
    </div>
  );
}
