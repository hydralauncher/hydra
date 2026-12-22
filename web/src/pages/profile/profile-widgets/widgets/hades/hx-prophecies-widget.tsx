import type { WidgetProps } from "../widget-props";
import { HadesWidget, HxTip, type HadesView } from "./hades-widget";

const TALL_ROWS = 14;
const SHORT_ROWS = 9;

const doneOf = ({ sample }: HadesView) =>
  sample.prophecies.items.filter((item) => item.status === "CashedOut").length;

const label = (view: HadesView) =>
  `${view.text.G("fated")}: ${view.text.L("fulfilled", {
    a: doneOf(view),
    b: view.sample.prophecies.total,
  })}`;

const rank = (status: string | null) => {
  if (status === "Complete") return 0;
  if (status === "CashedOut") return 2;
  return 1;
};

function render(view: HadesView) {
  const { sample, size, text, I } = view;
  const { prophecies } = sample;
  const done = doneOf(view);
  const list = prophecies.items
    .slice()
    .sort((a, b) => rank(a.status) - rank(b.status));
  const count = size === "2x4" ? TALL_ROWS : SHORT_ROWS;
  const percent = prophecies.total ? (100 * done) / prophecies.total : 0;
  return (
    <>
      <div className="panel" />
      <div className="body">
        <div className="ttl f-title">{text.G("fated")}</div>
        <div className="prog f-ui num">
          <span>{text.L("fulfilled", { a: done, b: prophecies.total })}</span>
          <div className="tr">
            <div className="fl" style={{ width: `${percent}%` }} />
          </div>
        </div>
        {list.slice(0, count).map((item) => {
          const state = (() => {
            if (item.status === "CashedOut") return "done";
            if (item.status === "Complete") return "ready";
            return "";
          })();
          const name = text.T("quest", item.id) ?? "";
          return (
            <HxTip
              key={item.id}
              className={`q ${state} a`}
              name={name}
              sub={state === "ready" ? text.L("ready") : ""}
              body={text.T("quest", item.id, "d") ?? ""}
              aria-label={
                state === "ready" ? `${name}, ${text.L("ready")}` : name
              }
            >
              {state === "done" ? (
                <img src={I("icon:questDone")} alt="" />
              ) : null}
              {state === "ready" ? (
                <img src={I("icon:questNew")} alt="" />
              ) : null}
              {state === "done" || state === "ready" ? null : (
                <span className="dot">·</span>
              )}
              <span className="n">{name}</span>
              {state === "ready" ? (
                <span className="tag f-ui">{text.L("ready")}</span>
              ) : null}
            </HxTip>
          );
        })}
      </div>
    </>
  );
}

export function HxPropheciesWidget(props: Readonly<WidgetProps>) {
  return (
    <HadesWidget
      {...props}
      type="g_hades_prophecies"
      label={label}
      render={render}
    />
  );
}
