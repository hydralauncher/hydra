import { useRef, useState, type CSSProperties } from "react";
import cn from "classnames";
import type { WidgetProps } from "../widget-props";
import { STAKE_COLORS, STAKE_KEYS } from "./balatro-constants";
import { readNumber, readStakes } from "./balatro-data";
import { juice } from "./balatro-motion";
import type { BalatroText } from "./balatro-text";
import { BalatroWidget, Panel, type BalatroView } from "./balatro-widget";

interface StakeRow {
  index: number;
  id: string;
  key: string;
  color: string;
  wins: number;
  losses: number;
}

const readStakeRows = (data: Record<string, unknown>): StakeRow[] => {
  const byId = new Map(readStakes(data).map((stake) => [stake.id, stake]));
  return STAKE_KEYS.map((key, position) => {
    const id = `stake_${key}`;
    const stake = byId.get(id);
    return {
      index: position + 1,
      id,
      key,
      color: STAKE_COLORS[position],
      wins: stake?.wins ?? 0,
      losses: stake?.losses ?? 0,
    };
  });
};

const highestWon = (data: Record<string, unknown>, rows: StakeRow[]) => {
  const fromData = readNumber(data, "highestStakeWon");
  if (fromData >= 1 && fromData <= 8) return fromData;
  return rows.reduce((best, row) => (row.wins > 0 ? row.index : best), 0);
};

const withColor = (color: string) => ({ "--sc": color }) as CSSProperties;

const winsLosses = (text: BalatroText, wins: number, losses: number) =>
  `${text.plural(wins, ["win", "wins"], ["vitória", "vitórias"])} · ${text.plural(losses, ["loss", "losses"], ["derrota", "derrotas"])}`;

function StakesPanel({ view }: Readonly<{ view: BalatroView }>) {
  const { data, art, text } = view;
  const rows = readStakeRows(data);
  const high = highestWon(data, rows);
  const [picked, setPicked] = useState<number | null>(null);
  const selected = picked ?? Math.max(1, high);
  const heroRef = useRef<HTMLDivElement>(null);
  const beaten = rows.filter((row) => row.wins > 0).length;

  const pick = (index: number) => {
    setPicked(index);
    requestAnimationFrame(() => {
      const chip =
        heroRef.current?.querySelector<HTMLElement>(".bal-on .bal-cw");
      if (chip) juice(chip, 0.25, 0.06);
    });
  };

  return (
    <Panel
      title={text.T("Stakes", "Apostas")}
      subtitle={
        high
          ? text.T(
              `Highest won: ${text.name(rows[high - 1].id)}`,
              `Maior vencida: ${text.name(rows[high - 1].id)}`
            )
          : text.T("No stake won yet", "Nenhuma aposta vencida ainda")
      }
    >
      <div className="bal-hset bal-hset--stakes" ref={heroRef}>
        {rows.map((row) => {
          const dark = row.index === 1 || row.index === 8;
          return (
            <div
              key={row.id}
              className={cn("bal-shero", {
                "bal-on": row.index === selected,
              })}
            >
              <span className="bal-cw bal-schip" style={withColor(row.color)}>
                <img src={art.src(row.id)} alt="" draggable={false} />
              </span>
              <div className="bal-sinfo">
                <div className="bal-sn">
                  <span
                    className="bal-pill"
                    style={{
                      background: row.color,
                      ...(dark ? { color: "#374244", textShadow: "none" } : {}),
                    }}
                  >
                    {text.name(row.id)}
                  </span>
                  {row.wins > 0 && (
                    <span
                      className="bal-pill"
                      style={{ background: "var(--bal-green)", fontSize: 15 }}
                    >
                      {text.T("Won", "Vencida")} ✓
                    </span>
                  )}
                </div>
                <div
                  className="bal-dd"
                  dangerouslySetInnerHTML={{
                    __html: text.stakeDescription(row.id),
                  }}
                />
                <div className="bal-wl">
                  <span
                    className="bal-pill"
                    style={{ background: "var(--bal-green)" }}
                  >
                    {text.plural(
                      row.wins,
                      ["win", "wins"],
                      ["vitória", "vitórias"]
                    )}
                  </span>
                  <span
                    className="bal-pill"
                    style={{ background: "var(--bal-red)" }}
                  >
                    {text.plural(
                      row.losses,
                      ["loss", "losses"],
                      ["derrota", "derrotas"]
                    )}
                  </span>
                </div>
              </div>
            </div>
          );
        })}
      </div>
      <div className="bal-track">
        <div className="bal-rail">
          <i
            style={
              {
                width: `${high ? ((high - 1) / (STAKE_KEYS.length - 1)) * 100 : 0}%`,
                "--x": Math.max(1, high - 1),
              } as CSSProperties
            }
          />
        </div>
        {rows.map((row) => {
          let tone = "bal-st--off";
          if (row.wins) tone = "bal-st--won";
          else if (row.losses) tone = "bal-st--tried";
          return (
            <button
              key={row.id}
              type="button"
              className={cn("bal-st bal-tw", tone, {
                "bal-st--sel": row.index === selected,
              })}
              aria-pressed={row.index === selected}
              style={withColor(row.color)}
              onClick={() => pick(row.index)}
            >
              <span className="bal-cw">
                <img src={art.src(row.id)} alt="" draggable={false} />
              </span>
              <span className="bal-w1">
                {row.wins || row.losses ? (
                  <>
                    {row.wins}
                    <span>·</span>
                    <em>{row.losses}</em>
                  </>
                ) : (
                  <span>–</span>
                )}
              </span>
              <span className="bal-tp">
                <b>{text.name(row.id)}</b>
                <i>{winsLosses(text, row.wins, row.losses)}</i>
              </span>
            </button>
          );
        })}
      </div>
      <div className="bal-prog">
        <span>{text.T("Stakes beaten", "Apostas vencidas")}</span>
        <span className="bal-pb">
          {rows.map((row) => (
            <i
              key={row.id}
              style={{ background: row.wins > 0 ? row.color : "#2b3436" }}
            />
          ))}
        </span>
        <b>{beaten}/8</b>
      </div>
    </Panel>
  );
}

const renderStakes = (view: BalatroView) => <StakesPanel view={view} />;

function renderStakesStrip({ data, art, text }: BalatroView) {
  const rows = readStakeRows(data);
  const high = highestWon(data, rows);
  return (
    <Panel
      variant="strip"
      title={text.label("b_stake")}
      color="var(--bal-grey)"
      subtitle={
        high
          ? `${text.T("Highest win", "Maior vitória")}: ${text.name(rows[high - 1].id)}`
          : text.T("No stake won yet", "Nenhuma aposta vencida ainda")
      }
    >
      <div className="bal-srow">
        {rows.map((row) => (
          <div
            key={row.id}
            className={cn("bal-sc", { "bal-sc--won": row.wins > 0 })}
          >
            <img src={art.src(row.id)} alt="" draggable={false} />
            <span>{row.wins}</span>
          </div>
        ))}
      </div>
    </Panel>
  );
}

export function BalStakesWidget(props: Readonly<WidgetProps>) {
  return <BalatroWidget {...props} type="g_bal_stakes" render={renderStakes} />;
}

export function BalStakesStripWidget(props: Readonly<WidgetProps>) {
  return (
    <BalatroWidget
      {...props}
      type="g_bal_stakes_strip"
      render={renderStakesStrip}
    />
  );
}
