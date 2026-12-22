import cn from "classnames";
import type { WidgetProps } from "../widget-props";
import { RES_KEYS } from "./hades-constants";
import { HadesWidget, HxTip, type HadesView } from "./hades-widget";

const NARROW_COUNT = 4;
const NARROW_ICON_HEIGHT_PX = 42;

const label = ({ sample, text }: HadesView) =>
  RES_KEYS.map((key) => `${text.R("res", key)} ${sample.resources[key]}`).join(
    ", "
  );

function render({ sample, size, text, I }: HadesView) {
  const wide = size === "4x1";
  const keys = wide ? RES_KEYS : RES_KEYS.slice(0, NARROW_COUNT);
  const hidden = wide
    ? ""
    : RES_KEYS.slice(NARROW_COUNT)
        .map((key) => `${text.R("res", key)} ${text.N(sample.resources[key])}`)
        .join(" · ");
  return (
    <div className="row">
      {keys.map((key) => {
        const amount = sample.resources[key];
        const name = text.R("res", key);
        return (
          <HxTip
            key={key}
            className={cn("it", "a", { zero: !amount })}
            name={name}
            sub={text.N(amount)}
            body={hidden}
            aria-label={`${name}, ${text.N(amount)}`}
          >
            <span className="v f-ui num">
              <img
                src={I(`icon:${key}`)}
                alt=""
                style={wide ? undefined : { height: NARROW_ICON_HEIGHT_PX }}
              />
              {text.N(amount)}
            </span>
            {wide ? <span className="l f-ui">{name}</span> : null}
          </HxTip>
        );
      })}
    </div>
  );
}

export function HxResourcesWidget(props: Readonly<WidgetProps>) {
  return (
    <HadesWidget
      {...props}
      type="g_hades_resources"
      label={label}
      render={render}
    />
  );
}
