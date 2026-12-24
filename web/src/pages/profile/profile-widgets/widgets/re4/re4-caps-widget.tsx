import { useEffect, useRef, useState, type CSSProperties } from "react";
import type { WidgetProps } from "../widget-props";
import { readOwnedCaps } from "./re4-data";
import { Re4Picture } from "./re4-picture";
import { Re4Widget, type Re4View } from "./re4-widget";

type Cap = readonly [
  id: number,
  x: number,
  y: number,
  name: string,
  nameWidth: number,
];

// Positions are the game's own cap board layout: 640 x 360, origin at its centre, y up.
const CAPS: readonly Cap[] = [
  [220, -247, -87, "Leon w/ Rocket Launcher", 364],
  [221, -146, -105, "Leon w/ Shotgun", 242],
  [222, -49, -109, "Leon w/ Handgun", 254],
  [223, 42, -109, "Ashley Graham", 210],
  [224, 138, -104, "Luis Sera", 125],
  [240, 236, -88, "Ada Wong", 150],
  [225, -265, -20, "Don Jose", 127],
  [226, -176, -42, "Don Diego", 151],
  [227, -81, -53, "Don Esteban", 175],
  [228, 73, -52, "Don Manuel", 172],
  [229, 167, -43, "Dr. Salvador", 169],
  [241, 255, -20, "Bella Sisters", 161],
  [230, -237, 30, "Merchant", 135],
  [231, -144, 14, "Zealot w/ Scythe", 237],
  [232, -49, 7, "Zealot w/ Shield", 229],
  [233, 42, 6, "Zealot w/ Bowgun", 259],
  [234, 137, 13, "Leader Zealot", 189],
  [242, 228, 31, "Don Pedro", 151],
  [235, -252, 92, "Soldier w/ Dynamite", 288],
  [236, -161, 75, "Soldier w/ Stun-rod", 275],
  [237, -67, 65, "Soldier w/ Hammer", 273],
  [238, 60, 65, "Isabel", 78],
  [239, 154, 75, "Maria", 82],
  [243, 243, 92, "J.J.", 41],
];
const FIRST_CAP = 220;
const BOARD = { w: 640, h: 360 };
const CAP = { w: 127, h: 190 };
const HIT = { x: 0.22, y: 0.2, w: 0.56, h: 0.8 };
const CURSOR = { x: 27, y: 67, w: 60, h: 127.5, line: 2 };
const LIGHT = { y: 240, size: 2353 };
const GUIDE = { x: -267, y: -140, w: 256, h: 34.2 };
const NAME_SHEET = { w: 364, h: 1416, row: 59, density: 2 };
const EXAM = { spriteScale: 1.15, spriteY: 160, nameY: 110, backY: 157 };
const BACK_HALF_HEIGHT = 12;

function ExamView({
  view,
  cap: [id, , , name, nameWidth],
  onClose,
}: Readonly<{ view: Re4View; cap: Cap; onClose: () => void }>) {
  const ref = useRef<HTMLDivElement>(null);
  const { art, box, text } = view;
  useEffect(() => ref.current?.focus({ preventScroll: true }), []);

  const k = box.h / BOARD.h;
  const center = box.h / 2;
  const { density, row } = NAME_SHEET;
  const spriteWidth = CAP.w * EXAM.spriteScale;
  const spriteHeight = CAP.h * EXAM.spriteScale;
  return (
    <div
      ref={ref}
      className="re4-exam"
      role="dialog"
      aria-label={name}
      tabIndex={-1}
      onContextMenu={(event) => {
        event.preventDefault();
        onClose();
      }}
      onKeyDown={(event) => {
        if (event.key !== "Escape" && event.key !== "Backspace") return;
        event.preventDefault();
        event.stopPropagation();
        onClose();
      }}
    >
      <img
        src={art("caps/examine.webp")}
        alt=""
        draggable={false}
        style={{
          left: (box.w - BOARD.w * k) / 2,
          top: 0,
          width: BOARD.w * k,
          height: box.h,
        }}
      />
      <img
        src={art(`caps/cap-${id}.webp`)}
        alt=""
        draggable={false}
        style={{
          left: (box.w - spriteWidth) / 2,
          top: EXAM.spriteY - spriteHeight / 2,
          width: spriteWidth,
          height: spriteHeight,
        }}
      />
      <span
        className="re4-exam__name"
        aria-hidden
        style={{
          left: (box.w - nameWidth / density) / 2,
          top: center + EXAM.nameY * k,
          width: nameWidth / density,
          height: row / density,
          backgroundImage: `url("${art("caps/names.webp")}")`,
          backgroundSize: `${NAME_SHEET.w / density}px ${NAME_SHEET.h / density}px`,
          backgroundPosition: `0 ${(-(id - FIRST_CAP) * row) / density}px`,
        }}
      />
      <button
        type="button"
        className="re4-exam__back"
        style={{ top: center + EXAM.backY * k - BACK_HALF_HEIGHT }}
        onClick={onClose}
      >
        <kbd>Esc</kbd>
        {text.t("widget_re4_caps_back")}
      </button>
    </div>
  );
}

function CapsCard({ view }: Readonly<{ view: Re4View }>) {
  const owned = readOwnedCaps(view.data);
  const [hovered, setHovered] = useState<number | null>(null);
  const [opened, setOpened] = useState<number | null>(null);
  const buttons = useRef(new Map<number, HTMLButtonElement>());
  const lastOpened = useRef<number | null>(null);
  const { art, box, text } = view;

  const s = box.w / BOARD.w;
  const boardHeight = BOARD.h * s;
  const boardTop = box.h - boardHeight;
  const px = (x: number) => (BOARD.w / 2 + x) * s;
  const py = (y: number) => boardTop + (BOARD.h / 2 - y) * s;
  const capWidth = CAP.w * s;
  const capHeight = CAP.h * s;
  const placeOf = ([, x, y]: Cap): CSSProperties => ({
    left: px(x) - capWidth / 2,
    top: py(y) - capHeight / 2,
    width: capWidth,
    height: capHeight,
  });
  const count = CAPS.filter(([id]) => owned.has(id)).length;
  const farthestFirst = [...CAPS].sort((a, b) => b[2] - a[2]);
  const focused = CAPS.find(([id]) => id === (opened ?? hovered));
  const exam = CAPS.find(([id]) => id === opened);

  const close = () => {
    lastOpened.current = opened;
    setOpened(null);
  };

  useEffect(() => {
    if (opened !== null || lastOpened.current === null) return;
    buttons.current.get(lastOpened.current)?.focus({ preventScroll: true });
    lastOpened.current = null;
  }, [opened]);

  return (
    <div
      className="re4-caps"
      role="group"
      aria-label={text.t("widget_re4_caps_summary", {
        count,
        total: CAPS.length,
      })}
    >
      <div className="re4-caps__board" inert={exam !== undefined}>
        <Re4Picture
          view={view}
          path="caps/board.webp"
          width={box.w}
          height={boardHeight}
          className="re4-caps__blur"
        />
        <Re4Picture
          view={view}
          path="caps/board.webp"
          width={box.w}
          height={boardHeight}
          style={{ left: 0, top: boardTop, width: box.w, height: boardHeight }}
        />
        {farthestFirst.map(
          (cap) =>
            owned.has(cap[0]) && (
              <img
                key={cap[0]}
                src={art(`caps/cap-${cap[0]}.webp`)}
                alt=""
                draggable={false}
                style={placeOf(cap)}
              />
            )
        )}
        <img
          className="re4-caps__light"
          src={art("caps/light.png")}
          alt=""
          draggable={false}
          style={{
            left: px(0) - (LIGHT.size * s) / 2,
            top: py(LIGHT.y) - (LIGHT.size * s) / 2,
            width: LIGHT.size * s,
            height: LIGHT.size * s,
          }}
        />
        <div className="re4-caps__shade" />
        <span className="re4-caps__title">
          {text.t("widget_re4_caps_title")}
        </span>
        <span className="re4-caps__count">
          {count}
          <small>/{CAPS.length}</small>
        </span>
        {focused && (
          <span
            className="re4-caps__cursor"
            aria-hidden
            style={
              {
                left: px(focused[1]) - CURSOR.x * s,
                top: py(focused[2]) - CURSOR.y * s,
                width: CURSOR.w * s,
                height: CURSOR.h * s,
                "--line": `${CURSOR.line * s}px`,
              } as CSSProperties
            }
          >
            <i />
          </span>
        )}
        {focused && !exam && (
          <img
            src={art("caps/detail-view.webp")}
            alt=""
            draggable={false}
            style={{
              left: px(GUIDE.x),
              top: py(GUIDE.y),
              width: GUIDE.w * s,
              height: GUIDE.h * s,
            }}
          />
        )}
        {CAPS.map((cap) => {
          const [id, x, y, name] = cap;
          const isOwned = owned.has(id);
          const leave = () =>
            setHovered((current) => (current === id ? null : current));
          return (
            <button
              key={id}
              ref={(element) => {
                if (element) buttons.current.set(id, element);
                else buttons.current.delete(id);
              }}
              type="button"
              className="re4-caps__cap"
              aria-disabled={!isOwned}
              aria-label={text.t(
                isOwned ? "widget_re4_caps_won" : "widget_re4_caps_not_won",
                { name }
              )}
              onClick={() => {
                if (isOwned) setOpened(id);
              }}
              onPointerEnter={() => setHovered(id)}
              onPointerLeave={leave}
              onFocus={() => setHovered(id)}
              onBlur={leave}
              style={{
                left: px(x) - capWidth / 2 + capWidth * HIT.x,
                top: py(y) - capHeight / 2 + capHeight * HIT.y,
                width: capWidth * HIT.w,
                height: capHeight * HIT.h,
                zIndex: Math.round(BOARD.h / 2 - y),
              }}
            />
          );
        })}
      </div>
      {exam && <ExamView view={view} cap={exam} onClose={close} />}
    </div>
  );
}

const renderCaps = (view: Re4View) => <CapsCard view={view} />;

export function Re4CapsWidget(props: Readonly<WidgetProps>) {
  return <Re4Widget {...props} type="g_re4_caps" render={renderCaps} />;
}
