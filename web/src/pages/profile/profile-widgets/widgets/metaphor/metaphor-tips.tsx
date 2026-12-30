import type { CSSProperties, ReactNode } from "react";
import cn from "classnames";
import { Digits, FitSprite, Sprite, Tip } from "./metaphor-parts";
import { share, type MetaphorView } from "./metaphor-view";
import type { Vitals } from "./metaphor-data";

export function TipCard({
  view,
  kind,
  title,
  value,
  art,
  children,
}: Readonly<{
  view: MetaphorView;
  kind?: string;
  title: string;
  value?: ReactNode;
  art?: ReactNode;
  children?: ReactNode;
}>) {
  const gu = view.art.src("g");
  return (
    <Tip view={view}>
      <span
        className={cn("mf-k6", kind)}
        style={
          {
            "--mf-gu": gu ? `url(${JSON.stringify(gu)})` : "none",
          } as CSSProperties
        }
      >
        <i className="mf-k6b" />
        {art && <span className="mf-k6a">{art}</span>}
        <span className="mf-k6h">
          <Sprite view={view} id="k:win" h={52} />
          <span className={cn("mf-h4", { "mf-h4--long": title.length > 16 })}>
            {title}
          </span>
          {value && <span className="mf-k6v">{value}</span>}
        </span>
        <span className="mf-k6c">{children}</span>
        <Sprite view={view} id="k:sek" h={8} className="mf-k6s" />
      </span>
    </Tip>
  );
}

export function RankValue({
  view,
  rank,
  max,
}: Readonly<{ view: MetaphorView; rank: number; max?: number }>) {
  return (
    <>
      <i className="mf-k6r">
        <FitSprite view={view} id="l:rank" w={44} h={8} />
      </i>
      <Digits view={view} value={rank} set="rn" h={20} />
      {max && <i className="mf-k6m">/{max}</i>}
    </>
  );
}

export const Meter = ({
  value,
  from = 0,
  to,
}: Readonly<{ value: number; from?: number; to: number }>) => (
  <i className="mf-k6p">
    <i style={{ width: share(value - from, to - from) }} />
  </i>
);

export function Bar({
  value,
  max,
  tone,
}: Readonly<{ value: number; max: number; tone: "g" | "b" }>) {
  return (
    <i className={cn("mf-bar", `mf-${tone}`)}>
      <i style={{ width: share(value, max) }} />
    </i>
  );
}

export function VitalsRow({ vitals }: Readonly<{ vitals: Vitals }>) {
  return (
    <span className="mf-k6q">
      <span className="mf-hp">
        <i>HP</i>
        <b>{vitals.hp}</b>
        <small>/{vitals.maxHp}</small>
        <Bar value={vitals.hp} max={vitals.maxHp} tone="g" />
      </span>
      <span className="mf-mp">
        <i>MP</i>
        <b>{vitals.mp}</b>
        <small>/{vitals.maxMp}</small>
        <Bar value={vitals.mp} max={vitals.maxMp} tone="b" />
      </span>
    </span>
  );
}
