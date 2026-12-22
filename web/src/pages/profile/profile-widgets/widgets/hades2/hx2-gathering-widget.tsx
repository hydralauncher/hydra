import type { WidgetProps } from "../widget-props";
import { Hx2Img } from "./hades2-media";
import { Hades2Widget, type Hades2View } from "./hades2-widget";
import type { Hades2Gather } from "./hades2-types";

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
        <Hx2Img className="art" src={view.src("ui/pause_2x2.webp")} />
        <div className="heading a">{text.G("WeaponShop_Tools")}</div>
        <div className="grid">{items}</div>
      </>
    );
  }
  return (
    <>
      <div className="glow" />
      <Hx2Img className="art" src={view.src("ui/tools_4x1.webp")} />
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
