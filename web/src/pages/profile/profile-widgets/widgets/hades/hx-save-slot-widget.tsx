import type { ReactNode } from "react";
import type { WidgetProps } from "../widget-props";
import { HadesWidget, type HadesView } from "./hades-widget";

const label = ({ sample, text }: HadesView) => {
  const { profile } = sample;
  return `Hades: ${text.G("home")}, ${profile.attempts} ${text.L("attempts").toLowerCase()}, ${text.N(profile.totalDarkness)} ${text.R("res", "MetaPoints").toLowerCase()}`;
};

function Field({
  name,
  children,
}: Readonly<{ name: string; children: ReactNode }>) {
  return (
    <div className="fld a">
      <div className="lb f-ui">{name}</div>
      <div className="vl f-ui num">{children}</div>
    </div>
  );
}

function render({ sample, size, text, I, U }: HadesView) {
  const { profile } = sample;
  const fields = (
    <>
      <Field name={text.G("slotLoc")}>{text.G("home")}</Field>
      <Field name={text.G("slotRuns")}>{text.N(profile.attempts)}</Field>
      <Field name={text.G("slotDark")}>
        {text.N(profile.totalDarkness)}{" "}
        <img src={I("icon:MetaPoints")} alt="" className="dki" />
      </Field>
      <Field name={text.G("slotPlayed")}>{text.played(profile.savedAt)}</Field>
    </>
  );
  let mode: ReactNode = null;
  if (profile.hellMode) {
    mode = (
      <div className="mode hell f-ui">
        <img src={I("hell")} alt="" />
        {text.G("hellMode")}
      </div>
    );
  } else if (profile.godMode) {
    mode = (
      <div className="mode god f-ui">
        <img src={I("easy")} alt="" />
        {text.G("godMode")}
      </div>
    );
  }
  if (size === "1x3") {
    return (
      <>
        <img className="slotart" src={U("slot")} alt="" />
        <img className="slotart hi" src={U("slotHi")} alt="" />
        <div className="slotbody v">
          {fields}
          {mode}
        </div>
      </>
    );
  }
  return (
    <>
      <div className="slot9" />
      <div className="slot9 hi" />
      <div className={size === "2x1" ? "slotbody h two" : "slotbody h"}>
        {fields}
        {mode}
      </div>
    </>
  );
}

export function HxSaveSlotWidget(props: Readonly<WidgetProps>) {
  return (
    <HadesWidget
      {...props}
      type="g_hades_save_slot"
      label={label}
      render={render}
    />
  );
}
