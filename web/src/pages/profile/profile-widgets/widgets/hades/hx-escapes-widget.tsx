import type { WidgetProps } from "../widget-props";
import { HadesWidget, type HadesView } from "./hades-widget";

const label = ({ sample, text }: HadesView) =>
  `${text.L("escapes")}: ${sample.profile.escapes}`;

function render({ sample, text, I }: HadesView) {
  const { profile } = sample;
  return (
    <div className="es1">
      <div className="v f-title num a">
        <img src={I("icon:laurel")} alt="" />
        {text.N(profile.escapes)}
      </div>
      <div className="l f-ui">
        {profile.escapes ? text.L("escapes") : text.L("noEscape")}
      </div>
      {profile.heat ? (
        <div className="h f-ui num">
          <img src={I("icon:heat")} alt="" />
          {text.L("heatBest")} {profile.heat}
        </div>
      ) : null}
    </div>
  );
}

export function HxEscapesWidget(props: Readonly<WidgetProps>) {
  return (
    <HadesWidget
      {...props}
      type="g_hades_escapes"
      label={label}
      render={render}
    />
  );
}
