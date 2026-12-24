import type { ReactNode } from "react";
import type { WidgetProps } from "../widget-props";
import { HadesWidget, type HadesView } from "./hades-widget";

const LOCATION_BIOMES = new Map([
  ["Location_Tartarus", "Tartarus"],
  ["Location_Asphodel", "Asphodel"],
  ["Location_Elysium", "Elysium"],
  ["Location_Styx", "Styx"],
  ["Location_Surface", "Surface"],
  ["Location_Secret", "Chaos"],
]);

const placeName = ({ sample, text }: HadesView) => {
  const biome = LOCATION_BIOMES.get(sample.profile.location);
  return biome ? text.R("biome", biome) : text.G("home");
};

const label = (view: HadesView) => {
  const { sample, text } = view;
  const { profile } = sample;
  return `Hades: ${placeName(view)}, ${profile.attempts} ${text.L("attempts").toLowerCase()}, ${text.N(profile.totalDarkness)} ${text.R("res", "MetaPoints").toLowerCase()}`;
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

function render(view: HadesView) {
  const { sample, size, text, I } = view;
  const { profile } = sample;
  const fields = (
    <>
      <Field name={text.G("slotLoc")}>{placeName(view)}</Field>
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
  let layout = "slotbody h";
  if (size === "1x3") layout = "slotbody v";
  else if (size === "2x1") layout = "slotbody h two";
  return (
    <div className={layout}>
      {fields}
      {mode}
    </div>
  );
}

function backdrop({ size, U }: HadesView) {
  if (size === "1x3") {
    return (
      <>
        <img className="slotart" src={U("slot")} alt="" />
        <img className="slotart hi" src={U("slotHi")} alt="" />
      </>
    );
  }
  return (
    <>
      <div className="slot9" />
      <div className="slot9 hi" />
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
      backdrop={backdrop}
    />
  );
}
