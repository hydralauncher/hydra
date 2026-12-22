import type { CSSProperties, ReactNode } from "react";
import type { WidgetProps } from "../widget-props";
import { HollowKnightWidget, hkArt, type HkView } from "./hollow-knight-widget";
import { readHkGodhome } from "./hollow-knight-data";
import {
  HK_BIND,
  HK_BIND_KEY,
  HK_PANTHEONS,
  HK_VSIZE,
} from "./hollow-knight-game-text";
import type { HkGodhome, HkPantheon } from "./hollow-knight-types";

const DUST_COUNT = 8;
const DONE_TOKEN = "HKDONECOUNT";
const HALLOWNEST = "pantheon_of_hallownest";

const EMPTY_PANTHEON = (id: string): HkPantheon => ({
  id,
  unlocked: false,
  completed: false,
  allBindings: false,
  noHits: false,
  boundNail: false,
  boundShell: false,
  boundCharms: false,
  boundSoul: false,
});

type VKey = keyof typeof HK_VSIZE;

const vStyle = (key: VKey): CSSProperties =>
  ({
    "--u": `calc(100cqw / ${HK_VSIZE[key][0]})`,
    aspectRatio: `${HK_VSIZE[key][0]} / ${HK_VSIZE[key][1]}`,
  }) as CSSProperties;

function Dust() {
  return (
    <div className="dust" aria-hidden="true">
      {Array.from({ length: DUST_COUNT }, (_, i) => (
        <i key={i} />
      ))}
    </div>
  );
}

function Tip({ title, sub }: Readonly<{ title: string; sub?: string }>) {
  return (
    <span className="hk-tp">
      <b>{title}</b>
      {sub ? <small>{sub}</small> : null}
    </span>
  );
}

function Binds({ p, view }: Readonly<{ p: HkPantheon; view: HkView }>) {
  const { text } = view;
  return (
    <div className="pt-binds">
      {HK_BIND.map(([key, f]) => {
        const name = text.sentence(text.extra(HK_BIND_KEY[f]));
        const state = text.ui(p[key] ? "completed" : "not completed");
        return (
          <span className="hk-tw" key={f}>
            <img
              className={p[key] ? "on" : ""}
              src={hkArt(view.art, `ui/binding-${f}`)}
              alt={`${name}: ${state}`}
              draggable={false}
            />
            <Tip title={name} sub={state} />
          </span>
        );
      })}
    </div>
  );
}

function PtName({ id, view }: Readonly<{ id: string; view: HkView }>) {
  const { text } = view;
  const i = text.pantheonIndex(id);
  return (
    <div className="pt-name">
      <small>{text.sentence(text.extra(`PANTHEON_SUPER_${i}`))}</small>
      <span>{text.extra(`PANTHEON_MAIN_${i}`)}</span>
    </div>
  );
}

function stateOf(p: HkPantheon) {
  if (p.completed) return "done";
  return p.unlocked ? "open" : "locked";
}

function stateLabel(p: HkPantheon, view: HkView) {
  if (p.completed) return view.text.ui("Completed");
  return view.text.ui(p.unlocked ? "Unlocked" : "Sealed");
}

const featsOf = (p: HkPantheon, view: HkView) =>
  [
    p.allBindings && view.text.ui("All bindings"),
    p.noHits && view.text.ui("Hitless"),
  ]
    .filter(Boolean)
    .join(", ");

function gateIcon(p: HkPantheon) {
  if (!p.completed) return "gg-pgate-unbound";
  return p.allBindings ? "gg-pgate-radiant" : "gg-pgate-complete";
}

function lastRunParts(g: HkGodhome, view: HkView) {
  const { text } = view;
  const run = g.lastRun;
  const i = run?.pantheon ? text.pantheonIndex(run.pantheon) : 0;
  if (!run || !i) return null;
  return {
    label: text.ui("Last run:"),
    name: text.sentence(text.extra(`PANTHEON_MAIN_${i}`)),
    clock: text.clock(run.timerSeconds),
    damage: text.ui(run.knightDamaged ? "took damage" : "no damage"),
  };
}

function LastRun({
  g,
  view,
  className,
}: Readonly<{ g: HkGodhome; view: HkView; className?: string }>) {
  const parts = lastRunParts(g, view);
  if (!parts) {
    return <p className={className}>{view.text.ui("No run recorded")}</p>;
  }
  return (
    <p className={className}>
      {parts.label} <b>{parts.name}</b>, {parts.clock}, {parts.damage}
    </p>
  );
}

function LastRunTip({ g, view }: Readonly<{ g: HkGodhome; view: HkView }>) {
  const parts = lastRunParts(g, view);
  if (!parts) return <Tip title={view.text.ui("No run recorded")} />;
  return (
    <Tip
      title={`${parts.label} ${parts.name}`}
      sub={`${parts.clock}, ${parts.damage}`}
    />
  );
}

const furthest = (byId: Map<string, HkPantheon>) => {
  let k = 0;
  HK_PANTHEONS.forEach(([id], i) => {
    const p = byId.get(id);
    if (p && (p.unlocked || p.completed)) k = i;
  });
  return k;
};

function VCard({
  vkey,
  cls,
  label,
  role = "group",
  children,
}: Readonly<{
  vkey: VKey;
  cls: string;
  label: string;
  role?: string;
  children: ReactNode;
}>) {
  return (
    <section
      className={`hk v-card v-${vkey.replace("~", "-")}`}
      role={role}
      aria-label={label}
    >
      <div className={`screen vs ${cls}`} style={vStyle(vkey)}>
        <div className="haze" aria-hidden="true" />
        <Dust />
        {children}
      </div>
    </section>
  );
}

function PantheonMini({
  view,
  byId,
}: Readonly<{ view: HkView; byId: Map<string, HkPantheon> }>) {
  const id = HK_PANTHEONS[furthest(byId)][0];
  const p = byId.get(id) ?? EMPTY_PANTHEON(id);
  const title = view.text.pantheonTitle(id);
  const state = stateLabel(p, view);
  return (
    <VCard
      vkey="pantheons~mini"
      cls="pt-screen pm-screen"
      label={`Hollow Knight · ${title}, ${state}`}
      role="img"
    >
      <div
        className={`pm-door pt-door is-${stateOf(p)}${id === HALLOWNEST ? " is-hallownest" : ""} hk-tw`}
      >
        <div className="gate">
          <img src={hkArt(view.art, `doors/${id}`)} alt="" draggable={false} />
        </div>
        <Binds p={p} view={view} />
        <Tip title={title} sub={state} />
      </div>
    </VCard>
  );
}

function PantheonLast({
  g,
  view,
  byId,
  tall,
}: Readonly<{
  g: HkGodhome;
  view: HkView;
  byId: Map<string, HkPantheon>;
  tall: boolean;
}>) {
  const { text } = view;
  const vkey: VKey = tall ? "pantheons~tall" : "pantheons~last";
  const id = HK_PANTHEONS[furthest(byId)][0];
  const p = byId.get(id) ?? EMPTY_PANTHEON(id);
  const asleep = !g.godseekerAwake && !g.pantheons.some((x) => x.unlocked);
  const crest = hkArt(view.art, "ui/header");
  const foot = hkArt(view.art, "ui/footer");

  if (asleep) {
    return (
      <VCard
        vkey={vkey}
        cls={`pt-screen pl-screen is-asleep${tall ? " is-tall" : ""}`}
        label={`Hollow Knight · ${text.ui("Pantheons")}: ${text.ui("Godhome is still asleep.")}`}
      >
        <div className="pl-body is-asleep">
          <img className="pl-crest" src={crest} alt="" draggable={false} />
          <div className="pl-title">{text.ui("Pantheons")}</div>
          <p className="pl-asleep">{text.ui("Godhome is still asleep.")}</p>
          <img className="pl-foot" src={foot} alt="" draggable={false} />
        </div>
      </VCard>
    );
  }

  const feats = featsOf(p, view);
  const state = stateLabel(p, view);
  const title = text.pantheonTitle(id);
  return (
    <VCard
      vkey={vkey}
      cls={`pt-screen pl-screen${tall ? " is-tall" : ""}`}
      label={`Hollow Knight · ${text.ui("Furthest Pantheon reached")}: ${title}, ${state}`}
    >
      <div
        className={`pl-door pt-door is-${stateOf(p)}${id === HALLOWNEST ? " is-hallownest" : ""} hk-tw`}
      >
        <div className="gate">
          <img src={hkArt(view.art, `doors/${id}`)} alt="" draggable={false} />
        </div>
        <Tip title={title} sub={state} />
      </div>
      <div className="pl-body">
        <img className="pl-crest" src={crest} alt="" draggable={false} />
        <div className="hk-tw">
          <PtName id={id} view={view} />
          <Tip title={title} sub={feats ? `${state} · ${feats}` : state} />
        </div>
        <div className="pt-state">
          {state}
          {feats ? (
            <>
              {" · "}
              <i>{feats}</i>
            </>
          ) : null}
        </div>
        <Binds p={p} view={view} />
        <div className="hk-tw">
          <LastRun g={g} view={view} className="pl-last" />
          <LastRunTip g={g} view={view} />
        </div>
        <img className="pl-foot" src={foot} alt="" draggable={false} />
      </div>
    </VCard>
  );
}

function PantheonsCard({ view }: Readonly<{ view: HkView }>) {
  const { text } = view;
  const g = readHkGodhome(view.data);
  const byId = new Map(g.pantheons.map((p) => [p.id, p]));
  const v = view.variant;

  if (v === "last" || v === "tall") {
    return <PantheonLast g={g} view={view} byId={byId} tall={v === "tall"} />;
  }
  if (v === "mini") return <PantheonMini view={view} byId={byId} />;

  const done = HK_PANTHEONS.filter(([id]) => byId.get(id)?.completed).length;
  const asleep = !g.godseekerAwake && !g.pantheons.some((p) => p.unlocked);
  const doorsOnly = v === "doors";
  const lr = g.lastRun?.pantheon ? byId.get(g.lastRun.pantheon) : null;
  const header = hkArt(view.art, "ui/header");
  const footer = hkArt(view.art, "ui/footer");
  const countParts = text
    .ui("{0} of 5 completed", DONE_TOKEN)
    .split(DONE_TOKEN);

  return (
    <section
      className={`hk card-pantheons${doorsOnly ? " v-card" : ""}`}
      aria-label={text.ui("Hollow Knight Pantheons: {0} of 5 completed", done)}
    >
      <div
        className={`screen pt-screen${doorsOnly ? " vs is-doors" : ""}`}
        style={doorsOnly ? vStyle("pantheons~doors") : undefined}
      >
        <div className="haze" aria-hidden="true" />
        <Dust />
        {doorsOnly ? null : (
          <header className="pt-head">
            <img src={header} alt="" draggable={false} />
            <h1>{text.ui("Pantheons")}</h1>
          </header>
        )}
        <div className="pt-row">
          {HK_PANTHEONS.map(([id]) => {
            const p = byId.get(id) ?? EMPTY_PANTHEON(id);
            const feats = featsOf(p, view);
            const state = stateLabel(p, view);
            return (
              <div
                key={id}
                className={`pt-door is-${stateOf(p)}${id === HALLOWNEST ? " is-hallownest" : ""} hk-tw`}
              >
                <div className="gate">
                  <img
                    src={hkArt(view.art, `doors/${id}`)}
                    alt=""
                    draggable={false}
                  />
                </div>
                <PtName id={id} view={view} />
                <div className="pt-state">{state}</div>
                <Binds p={p} view={view} />
                <div className="pt-feats">{feats}</div>
                <Tip
                  title={text.pantheonTitle(id)}
                  sub={feats ? `${state} · ${feats}` : state}
                />
              </div>
            );
          })}
        </div>
        {asleep ? (
          <p className="pt-asleep">
            {text.ui("Godhome is still asleep.")}
            <small>
              {text.ui(
                "Wake the Godseeker in the Junk Pit to open the Pantheons."
              )}
            </small>
          </p>
        ) : null}
        {doorsOnly ? (
          <>
            <aside className="pd-side l">
              <img className="pd-orn" src={header} alt="" draggable={false} />
            </aside>
            <aside className="pd-side r">
              <img className="pd-orn" src={footer} alt="" draggable={false} />
              <div className="pd-txt">
                {lr ? (
                  <img
                    className="pd-icon gate"
                    src={hkArt(view.art, `game/ui/${gateIcon(lr)}`)}
                    alt=""
                    draggable={false}
                  />
                ) : null}
                <LastRun g={g} view={view} />
              </div>
            </aside>
          </>
        ) : (
          <footer className="pt-base">
            <span>
              {countParts[0]}
              <b>{done}</b>
              {countParts[1]}
            </span>
            <img src={footer} alt="" draggable={false} />
            <LastRunSpan g={g} view={view} />
          </footer>
        )}
      </div>
    </section>
  );
}

function LastRunSpan({ g, view }: Readonly<{ g: HkGodhome; view: HkView }>) {
  const parts = lastRunParts(g, view);
  if (!parts) return <span>{view.text.ui("No run recorded")}</span>;
  return (
    <span>
      {parts.label} <b>{parts.name}</b>, {parts.clock}, {parts.damage}
    </span>
  );
}

export function HkPantheonsWidget(props: Readonly<WidgetProps>) {
  return (
    <HollowKnightWidget
      {...props}
      type="g_hk_pantheons"
      render={(view) => <PantheonsCard view={view} />}
    />
  );
}
