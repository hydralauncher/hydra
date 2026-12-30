import type { ReactNode } from "react";
import { createStatsWidget } from "../slot-game/stats-widget";
import {
  CharacterRow,
  Coins,
  EquipmentBoard,
  GearColumn,
  Hotbar,
  InventoryGrid,
  Loadout,
  Playtime,
  type CardProps,
} from "./terraria-character-cards";
import { Empty, Stage } from "./terraria-parts";
import {
  hasTerrariaText,
  useTerrariaText,
  type TerrariaText,
} from "./terraria-text";
import type {
  Character,
  Equipment,
  TerrariaData,
  TerrariaWidgetType,
  World,
} from "./terraria-types";
import {
  Banners,
  Bosses,
  Dryad,
  Graveyard,
  Guide,
  Hunted,
  Ores,
  Residents,
  WorldRow,
  Worlds,
} from "./terraria-world-cards";
import "./terraria.scss";

const terrariaWidget = createStatsWidget<TerrariaWidgetType, TerrariaText>({
  name: "terraria",
  useNames: useTerrariaText,
  hasNames: hasTerrariaText,
});

function build(
  type: TerrariaWidgetType,
  draw: (props: CardProps) => ReactNode,
  background?: "panel"
) {
  return terrariaWidget<TerrariaData>({
    type,
    needsNames: true,
    hasControls: true,
    read: (data) => data as TerrariaData,
    summary: (data, text) =>
      [text.t(`widget_${type}_name`), data.character?.name, data.world?.name]
        .filter(Boolean)
        .join(", "),
    render: (data, view) => (
      <Stage
        type={type}
        size={view.size}
        box={view.box}
        outerScale={view.scale}
        art={view.art}
        text={view.names}
        isEditing={view.isEditing}
        background={background}
      >
        {(size, natural) => draw({ data, size, natural })}
      </Stage>
    ),
  });
}

const character = (
  type: TerrariaWidgetType,
  draw: (props: CardProps & { character: Character }) => ReactNode,
  background?: "panel"
) =>
  build(
    type,
    (props) =>
      props.data.character ? (
        draw({ ...props, character: props.data.character })
      ) : (
        <Empty message="nosave" natural={props.natural} />
      ),
    background
  );

const equipped = (
  type: TerrariaWidgetType,
  draw: (
    props: CardProps & { character: Character; equipment: Equipment }
  ) => ReactNode
) =>
  character(type, (props) =>
    props.data.equipment ? (
      draw({ ...props, equipment: props.data.equipment })
    ) : (
      <Empty message="nosave" natural={props.natural} />
    )
  );

const world = (
  type: TerrariaWidgetType,
  draw: (props: CardProps & { world: World }) => ReactNode,
  background?: "panel"
) =>
  build(
    type,
    (props) =>
      props.data.world ? (
        draw({ ...props, world: props.data.world })
      ) : (
        <Empty message="noworld" natural={props.natural} />
      ),
    background
  );

export const TerrariaCharacterWidget = character(
  "g_terraria_character",
  (props) => <CharacterRow {...props} />,
  "panel"
);
export const TerrariaEquipmentWidget = equipped(
  "g_terraria_equipment",
  (props) => <EquipmentBoard {...props} />
);
export const TerrariaInventoryWidget = character(
  "g_terraria_inventory",
  (props) => <InventoryGrid {...props} />
);
export const TerrariaBossesWidget = world("g_terraria_bosses", (props) => (
  <Bosses {...props} />
));
export const TerrariaBannersWidget = world("g_terraria_banners", (props) => (
  <Banners {...props} />
));
export const TerrariaGraveyardWidget = world(
  "g_terraria_graveyard",
  (props) => <Graveyard {...props} />
);
export const TerrariaWorldWidget = world(
  "g_terraria_world",
  (props) => <WorldRow {...props} />,
  "panel"
);
export const TerrariaDryadWidget = world("g_terraria_dryad", (props) => (
  <Dryad {...props} />
));
export const TerrariaResidentsWidget = world(
  "g_terraria_residents",
  (props) => <Residents {...props} />
);
export const TerrariaCoinsWidget = character("g_terraria_coins", (props) => (
  <Coins {...props} />
));
export const TerrariaHuntedWidget = world("g_terraria_hunted", (props) => (
  <Hunted {...props} />
));
export const TerrariaOresWidget = world("g_terraria_ores", (props) => (
  <Ores {...props} />
));
export const TerrariaGuideWidget = world("g_terraria_guide", (props) => (
  <Guide {...props} />
));
export const TerrariaHotbarWidget = character("g_terraria_hotbar", (props) => (
  <Hotbar {...props} />
));
export const TerrariaPlaytimeWidget = character(
  "g_terraria_playtime",
  (props) => <Playtime {...props} />
);
export const TerrariaLoadoutWidget = equipped("g_terraria_loadout", (props) => (
  <Loadout {...props} />
));
export const TerrariaGearWidget = equipped("g_terraria_gear", (props) => (
  <GearColumn {...props} />
));
export const TerrariaWorldsWidget = build("g_terraria_worlds", (props) =>
  props.data.worlds?.length ? (
    <Worlds {...props} />
  ) : (
    <Empty message="noworld" natural={props.natural} />
  )
);
