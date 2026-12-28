import type { WidgetProps } from "../widget-props";
import { HadesWidget, type HadesView } from "./hades-widget";

const RUNS_BAR_MAX_PX = 110;

const label = ({ sample, text }: HadesView) =>
  `${text.G("record")}: ` +
  sample.records.weapons
    .map(
      (weapon) =>
        `${text.T("weapon", weapon.id)} ${weapon.clears} ${text.G("clears").toLowerCase()}, ${text.G("heat").toLowerCase()} ${weapon.heat}`
    )
    .join("; ");

function render({ sample, size, text, I }: HadesView) {
  const weapons = sample.records.weapons;
  const wide = size === "3x2";
  const maxRuns = Math.max(1, ...weapons.map((weapon) => weapon.runs));
  const bestTime = Math.min(
    ...weapons.map((weapon) => weapon.best || Infinity)
  );
  const bestHeat = Math.max(...weapons.map((weapon) => weapon.heat));
  return (
    <div className="body rc">
      <div
        className="ttl f-title"
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "baseline",
        }}
      >
        <span>{text.G("record")}</span>
        {sample.records.history ? null : (
          <span className="f-ui" style={{ fontSize: 15, color: "#8a8273" }}>
            {text.L("noRecord")}
          </span>
        )}
      </div>
      <table>
        <thead>
          <tr>
            <th>{text.L("weapon")}</th>
            {wide ? <th>{text.L("runs")}</th> : null}
            <th>{text.G("clears")}</th>
            <th>{text.L("fastest")}</th>
            <th>{text.G("heat")}</th>
          </tr>
        </thead>
        <tbody>
          {weapons.map((weapon) => {
            const trait = sample.arms.find((arm) => arm.id === weapon.id)
              ?.aspects[0]?.trait;
            let bestClass = "";
            if (weapon.best == null) bestClass = "dim";
            else if (weapon.best === bestTime) bestClass = "best";
            let heatClass = "";
            if (!weapon.heat) heatClass = "dim";
            else if (weapon.heat === bestHeat) heatClass = "best";
            return (
              <tr key={weapon.id} className="a">
                <td>
                  <span className="w">
                    {trait ? <img src={I(`aspect:${trait}`)} alt="" /> : null}
                    {text.T("weapon", weapon.id)}
                  </span>
                </td>
                {wide ? (
                  <td className={`${weapon.runs ? "" : "dim"} num`}>
                    {weapon.runs ? (
                      <span
                        className="bar"
                        style={{
                          width: Math.round(
                            (RUNS_BAR_MAX_PX * weapon.runs) / maxRuns
                          ),
                        }}
                      />
                    ) : null}
                    {weapon.runs || "—"}
                  </td>
                ) : null}
                <td className={`${weapon.clears ? "" : "dim"} num`}>
                  {weapon.clears || "—"}
                </td>
                <td className={`num ${bestClass}`}>{text.time(weapon.best)}</td>
                <td className={`num ${heatClass}`}>{weapon.heat || "—"}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

export function HxRecordsWidget(props: Readonly<WidgetProps>) {
  return (
    <HadesWidget
      {...props}
      type="g_hades_records"
      label={label}
      render={render}
    />
  );
}
