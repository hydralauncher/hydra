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
  `${text.t("widget_bal_ui_wins_count", { count: wins })} · ${text.t("widget_bal_ui_losses_count", { count: losses })}`;

const stakeLabel = (text: BalatroText, row: StakeRow) =>
  `${text.name(row.id)}: ${winsLosses(text, row.wins, row.losses)}`;

type StakesMode = "full" | "track" | "split";

function StakesPanel({
  view,
  mode,
}: Readonly<{ view: BalatroView; mode: StakesMode }>) {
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

  const current = rows[selected - 1];

  const hero = (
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
                    {text.t("widget_bal_ui_won")} ✓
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
                  {text.t("widget_bal_ui_wins_count", { count: row.wins })}
                </span>
                <span
                  className="bal-pill"
                  style={{ background: "var(--bal-red)" }}
                >
                  {text.t("widget_bal_ui_losses_count", { count: row.losses })}
                </span>
              </div>
            </div>
          </div>
        );
      })}
    </div>
  );

  const track = (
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
            aria-label={stakeLabel(text, row)}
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
            <span className="bal-tp bal-dtp">
              <b>{text.name(row.id)}</b>
              <i
                dangerouslySetInnerHTML={{
                  __html: text.stakeDescription(row.id),
                }}
              />
              <span className="bal-pl">
                {winsLosses(text, row.wins, row.losses)}
              </span>
            </span>
          </button>
        );
      })}
    </div>
  );

  const progress = (
    <div className="bal-prog">
      <span>{text.t("widget_bal_ui_stakes_beaten")}</span>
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
  );

  const subtitle = high
    ? text.t("widget_bal_ui_highest_won_stake", {
        stake: text.name(rows[high - 1].id),
      })
    : text.t("widget_bal_ui_no_stake_won_yet");

  if (mode === "split") {
    return (
      <Panel title={text.t("widget_bal_ui_stakes")}>
        <div
          className="bal-split"
          style={{ gridTemplateColumns: "1fr 1.25fr" }}
        >
          <div className="bal-stack" style={{ justifyContent: "center" }}>
            {hero}
          </div>
          <div
            className="bal-stack"
            style={{ justifyContent: "center", gap: 22 }}
          >
            {track}
            {progress}
          </div>
        </div>
      </Panel>
    );
  }

  if (mode === "track") {
    return (
      <Panel
        title={text.t("widget_bal_ui_stakes")}
        subtitle={subtitle}
        className="bal-spread"
      >
        <div className="bal-sline">
          <span
            className="bal-pill"
            style={{
              background: current.color,
              ...(current.index === 1 || current.index === 8
                ? { color: "#374244", textShadow: "none" }
                : {}),
            }}
          >
            {text.name(current.id)}
          </span>
          <span className="bal-pill" style={{ background: "var(--bal-green)" }}>
            {text.t("widget_bal_ui_wins_count", { count: current.wins })}
          </span>
          <span className="bal-pill" style={{ background: "var(--bal-red)" }}>
            {text.t("widget_bal_ui_losses_count", { count: current.losses })}
          </span>
        </div>
        {track}
        {progress}
      </Panel>
    );
  }

  return (
    <Panel
      title={text.t("widget_bal_ui_stakes")}
      subtitle={subtitle}
      className="bal-spread"
    >
      {hero}
      {track}
      {progress}
    </Panel>
  );
}

function renderStakesStrip({ data, art, text, size }: BalatroView) {
  const rows = readStakeRows(data);
  const high = highestWon(data, rows);
  const wide = size.w >= 4;
  return (
    <Panel
      variant="strip"
      title={text.label("b_stake")}
      color="var(--bal-grey)"
      subtitle={
        high
          ? text.t("widget_bal_ui_highest_win_stake", {
              stake: text.name(rows[high - 1].id),
            })
          : text.t("widget_bal_ui_no_stake_won_yet")
      }
    >
      <div className={cn("bal-srow", { "bal-srow--wide": wide })}>
        {rows.map((row) => (
          <button
            type="button"
            key={row.id}
            className={cn("bal-sc bal-tw", { "bal-sc--won": row.wins > 0 })}
            aria-label={stakeLabel(text, row)}
          >
            <img src={art.src(row.id)} alt="" draggable={false} />
            <span>
              {wide ? (
                <>
                  {row.wins}
                  <em> · {row.losses}</em>
                </>
              ) : (
                row.wins
              )}
            </span>
            <span className="bal-tp bal-dtp">
              <b>{text.name(row.id)}</b>
              <i
                dangerouslySetInnerHTML={{
                  __html: text.stakeDescription(row.id),
                }}
              />
              <span className="bal-pl">
                {winsLosses(text, row.wins, row.losses)}
              </span>
            </span>
          </button>
        ))}
      </div>
    </Panel>
  );
}

function renderStakes(view: BalatroView) {
  const { w, h } = view.size;
  if (h === 1) return renderStakesStrip(view);
  if (h === 2 && w >= 3) return <StakesPanel view={view} mode="split" />;
  if (h === 2) return <StakesPanel view={view} mode="track" />;
  return <StakesPanel view={view} mode="full" />;
}

export function BalStakesWidget(props: Readonly<WidgetProps>) {
  return <BalatroWidget {...props} type="g_bal_stakes" render={renderStakes} />;
}
