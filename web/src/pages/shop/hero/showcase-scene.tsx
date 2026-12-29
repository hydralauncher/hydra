import { FramedAvatar } from "@renderer/components/gamification";
import { WidgetMini } from "@renderer/pages/profile/profile-widgets/registry/widget-mini";
import "@renderer/pages/profile/profile-widgets/edit/widgets-panel.scss";
import { useShop } from "../shop-context";
import { artLeft, type SceneProps } from "./use-scene";

const ART = { width: 420, height: 240, top: 110 };
const AVATAR_SHARE = 0.72;
const WIDGET_WIDTH_SHARE = 1.5;

interface Place {
  x: number;
  y: number;
  size: number;
  turn: number;
  layer: number;
}

const CENTER: Place = { x: 220, y: 115, size: 150, turn: 0, layer: 3 };
const LEFT: Place = { x: 85, y: 135, size: 130, turn: -8, layer: 2 };
const RIGHT: Place = { x: 355, y: 131, size: 130, turn: 7, layer: 2 };
const BACK_LEFT: Place = { x: 135, y: 55, size: 104, turn: -4, layer: 1 };
const BACK_RIGHT: Place = { x: 315, y: 51, size: 104, turn: 5, layer: 1 };

const FANS: readonly (readonly Place[])[] = [
  [{ ...CENTER, x: 210, y: 120, size: 220 }],
  [
    { x: 120, y: 118, size: 170, turn: -5, layer: 2 },
    { x: 300, y: 122, size: 170, turn: 5, layer: 1 },
  ],
  [CENTER, LEFT, RIGHT],
  [
    { x: 145, y: 135, size: 150, turn: -4, layer: 3 },
    { x: 285, y: 135, size: 150, turn: 4, layer: 2 },
    { x: 50, y: 70, size: 110, turn: -9, layer: 1 },
    { x: 380, y: 70, size: 110, turn: 9, layer: 1 },
  ],
  [CENTER, LEFT, RIGHT, BACK_LEFT, BACK_RIGHT],
];

export function ShowcaseScene({
  width,
  items,
}: Readonly<Omit<SceneProps, "isActive">>) {
  const { profile } = useShop();
  const shown = items.slice(0, FANS.length);
  const places = FANS[shown.length - 1];

  return (
    <div
      className="shop-scene shop-scene--showcase"
      style={{ ...ART, left: artLeft(width, ART.width) }}
    >
      {shown.map((item, index) => {
        const { x, y, size, turn, layer } = places[index];
        return (
          <span
            key={item.id}
            className="shop-scene__piece"
            style={{ left: x, top: y, zIndex: layer, rotate: `${turn}deg` }}
          >
            {item.kind === "frame" ? (
              <FramedAvatar
                size={Math.round(size * AVATAR_SHARE)}
                frame={item.frame}
                src={profile.profileImageUrl}
                alt=""
              />
            ) : (
              <span style={{ width: size * WIDGET_WIDTH_SHARE }}>
                <WidgetMini type={item.widget} />
              </span>
            )}
          </span>
        );
      })}
    </div>
  );
}
