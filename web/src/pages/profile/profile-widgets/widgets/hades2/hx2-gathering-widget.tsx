import type { WidgetProps } from "../widget-props";
import { NAT } from "./hades2-constants";
import { Hx2Img } from "./hades2-media";
import { Hx2Stage } from "./hades2-parts";
import { Hades2Widget, type Hades2View } from "./hades2-widget";
import type { Hades2Gather } from "./hades2-types";

const ORNAMENT_PARTS = [
  { id: "left", shift: 0, clip: "inset(0 66.67% 0 0)" },
  { id: "middle", shift: 0.5, clip: "inset(0 33.33% 0 33.33%)" },
  { id: "right", shift: 1, clip: "inset(0 0 0 66.67%)" },
];

const total = (gather: Hades2Gather) =>
  gather.harvest +
  gather.shovel +
  gather.pickaxe +
  gather.fishing +
  gather.exorcism;

const label = ({ data, text }: Hades2View) =>
  `${text.G("WeaponShop_Tools")}: ${text.N(total(data.gather))}`;

interface Tile {
  icon: string;
  count: number;
  name: string;
}

const tiles = ({ data, text }: Hades2View): Tile[] => {
  const { gather } = data;
  const tool = (id: string) => text.T("tool", id) ?? id;
  return [
    {
      icon: "tool_Gather",
      count: gather.harvest,
      name: text.G("HarvestPointPlural"),
    },
    { icon: "tool_Shovel", count: gather.shovel, name: tool("ToolShovel") },
    { icon: "tool_Pickaxe", count: gather.pickaxe, name: tool("ToolPickaxe") },
    {
      icon: "tool_FishingRod",
      count: gather.fishing,
      name: tool("ToolFishingRod"),
    },
    {
      icon: "tool_ExorcismBook",
      count: gather.exorcism,
      name: tool("ToolExorcismBook"),
    },
    { icon: "fish", count: gather.fishKinds, name: text.L("fishKinds") },
  ];
};

function render(view: Hades2View) {
  const { text } = view;
  const items = tiles(view).map((tile) => (
    <div key={tile.icon} className={tile.count ? "t1 a" : "t1 a off"}>
      <Hx2Img src={view.icon(tile.icon)} />
      <b className="num">{text.N(tile.count)}</b>
      <span>{tile.name}</span>
    </div>
  ));
  if (view.size === "2x2") {
    return (
      <>
        <Hx2Stage view={view}>
          <Hx2Img className="art" src={view.src("ui/pause_2x2.webp")} />
          <div className="heading a">{text.G("WeaponShop_Tools")}</div>
          <div className="grid">{items}</div>
        </Hx2Stage>
      </>
    );
  }
  const [natW, natH] = NAT["4x1"];
  return (
    <>
      <div className="glow" />
      {ORNAMENT_PARTS.map((part) => (
        <Hx2Img
          key={part.id}
          className="ornament"
          src={view.src("ui/tools_4x1.webp")}
          style={{
            left: (view.width - natW) * part.shift,
            top: (view.height - natH) / 2,
            width: natW,
            height: natH,
            clipPath: part.clip,
          }}
        />
      ))}
      <div className="row">{items}</div>
    </>
  );
}

export function HxGatheringWidget(props: Readonly<WidgetProps>) {
  return (
    <Hades2Widget
      {...props}
      type="g_hades2_gathering"
      label={label}
      render={render}
    />
  );
}
