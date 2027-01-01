// The panel's own pieces, in Steam's look: cards, a pair of numbers, rows
// inside a card, a game's art, and the line icons.

import { Focusable } from "@decky/ui";
import { useEffect, useState, type CSSProperties, type ReactNode } from "react";

/** The colour of a line that asks something of the player. */
export const ATTENTION = "#ffc56e";
export const MUTED = "#b8bcbf";

const CSS = `
.hydra-card { background: rgba(255, 255, 255, 0.055); border-radius: 4px; overflow: hidden; }
.hydra-cap { font-size: 11px; line-height: 14px; letter-spacing: 0.5px; text-transform: uppercase; color: rgba(255, 255, 255, 0.55); }
.hydra-ell { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
.hydra-opt { display: flex; align-items: center; gap: 12px; padding: 11px 12px; border-top: 1px solid rgba(255, 255, 255, 0.08); color: #fff; }
.hydra-opt:first-child { border-top: 0; }
.hydra-opt .hydra-sub { color: ${MUTED}; }
.hydra-opt .hydra-dim { color: ${MUTED}; }
.hydra-press.hydra-focus { background: #fff; color: #23262e; }
.hydra-press.hydra-focus .hydra-sub, .hydra-press.hydra-focus .hydra-dim, .hydra-press.hydra-focus .hydra-title { color: #23262e; }
.hydra-row { display: flex; align-items: center; gap: 12px; padding: 8px 16px; margin: 0 -16px; }
.hydra-row.hydra-focus { background: rgba(255, 255, 255, 0.15); }
/* inside the edge: the card cuts off what is around it */
.hydra-lift.hydra-focus { outline: 2px solid #fff; outline-offset: -2px; border-radius: 4px; }
.hydra-card .DialogButton { margin: 0; }
`;

/** The panel's styles, once per view that uses them. A dialog is in another window and needs its own. */
export function Styles() {
  return <style>{CSS}</style>;
}

const PATHS = {
  cloud: <path d="M7 18.5a4.5 4.5 0 0 1-.6-8.96 6 6 0 0 1 11.5 1.5A3.8 3.8 0 0 1 17.5 18.5z" />,
  check: (
    <>
      <path d="M7 18.5a4.5 4.5 0 0 1-.6-8.96 6 6 0 0 1 11.5 1.5A3.8 3.8 0 0 1 17.5 18.5z" />
      <path d="M9.2 13.4l2 2 3.6-3.8" />
    </>
  ),
  down: (
    <>
      <path d="M7 18.5a4.5 4.5 0 0 1-.6-8.96 6 6 0 0 1 11.5 1.5A3.8 3.8 0 0 1 17.5 18.5z" />
      <path d="M12 10.6v5.2M9.8 13.8l2.2 2.2 2.2-2.2" />
    </>
  ),
  up: (
    <>
      <path d="M7 18.5a4.5 4.5 0 0 1-.6-8.96 6 6 0 0 1 11.5 1.5A3.8 3.8 0 0 1 17.5 18.5z" />
      <path d="M12 16v-5.2M9.8 12.8l2.2-2.2 2.2 2.2" />
    </>
  ),
  off: (
    <>
      <path d="M7 18.5a4.5 4.5 0 0 1-.6-8.96 6 6 0 0 1 11.5 1.5A3.8 3.8 0 0 1 17.5 18.5z" />
      <path d="M4.5 4.5l15 15" />
    </>
  ),
  warn: (
    <>
      <path d="M12 3.8l9.3 16.2H2.7z" />
      <path d="M12 10v4.6" />
      <circle cx="12" cy="17.3" r=".6" fill="currentColor" />
    </>
  ),
  deck: (
    <>
      <rect x="2.5" y="7" width="19" height="10" rx="3" />
      <rect x="8" y="9.2" width="8" height="5.6" rx=".6" />
      <circle cx="5.3" cy="10.6" r=".5" fill="currentColor" />
      <circle cx="18.7" cy="13.4" r=".5" fill="currentColor" />
    </>
  ),
  folder: (
    <path d="M3 7.5a1.5 1.5 0 0 1 1.5-1.5h4.3l2 2.2h8.7A1.5 1.5 0 0 1 21 9.7v7.8a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 17.5z" />
  ),
  file: (
    <>
      <path d="M6.5 3.5h7l4 4v13h-11z" />
      <path d="M13.5 3.5v4h4" />
    </>
  ),
  back: <path d="M19.5 12H5M11 6l-6 6 6 6" />,
  chevron: <path d="M9.5 6.5l5.5 5.5-5.5 5.5" />,
  clock: (
    <>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M12 7.5V12l3 2" />
    </>
  ),
  pencil: (
    <>
      <path d="M4 20l1-4.2L16.6 4.2a1.6 1.6 0 0 1 2.3 0l.9.9a1.6 1.6 0 0 1 0 2.3L8.2 19z" />
      <path d="M14.6 6.2l3.2 3.2" />
    </>
  ),
  plus: <path d="M12 5.5v13M5.5 12h13" />,
  tick: <path d="M5 12.5l4.5 4.5L19 7.5" />,
  arrowUp: <path d="M12 19V5.5M6 11.5l6-6 6 6" />,
  game: (
    <>
      <rect x="2.5" y="7" width="19" height="10" rx="3" />
      <path d="M7 10.5v3M5.5 12h3" />
      <circle cx="16.5" cy="12" r=".7" fill="currentColor" />
    </>
  ),
  home: <path d="M4 11l8-6.5 8 6.5v8.5h-5.5v-5h-5v5H4z" />,
  windows: (
    <>
      <rect x="4" y="4" width="7" height="7" />
      <rect x="13" y="4" width="7" height="7" />
      <rect x="4" y="13" width="7" height="7" />
      <rect x="13" y="13" width="7" height="7" />
    </>
  ),
};

export type IconName = keyof typeof PATHS;

export function Icon({ name, size = 18, color }: { name: IconName; size?: number; color?: string }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.7"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      style={{ flex: "none", display: "block", color }}
    >
      {PATHS[name]}
    </svg>
  );
}

export function Card({ children, style }: { children: ReactNode; style?: CSSProperties }) {
  return (
    <div className="hydra-card" style={style}>
      {children}
    </div>
  );
}

/** Two numbers side by side. */
export function Tiles({ items }: { items: [label: string, value: string][] }) {
  return (
    <div style={{ display: "grid", gridTemplateColumns: "repeat(2, minmax(0, 1fr))", gap: 8 }}>
      {items.map(([label, value]) => (
        <Card key={label} style={{ padding: "10px 12px 11px" }}>
          <div className="hydra-cap">{label}</div>
          <div
            className="hydra-ell"
            style={{
              marginTop: 3,
              fontSize: 20,
              lineHeight: "24px",
              fontWeight: 700,
              color: "#fff",
              fontVariantNumeric: "tabular-nums",
              minHeight: 24,
            }}
          >
            {value}
          </div>
        </Card>
      ))}
    </div>
  );
}

/** What a card says first: an icon, a label and a line under it. */
export function State({
  icon,
  label,
  detail,
  attention,
}: {
  icon: IconName;
  label: string;
  detail?: ReactNode;
  attention?: boolean;
}) {
  const color = attention ? ATTENTION : "#fff";
  return (
    <div style={{ display: "flex", alignItems: "center", gap: 10, padding: "12px 12px 10px" }}>
      <Icon name={icon} size={22} color={color} />
      <div style={{ minWidth: 0 }}>
        <div style={{ fontSize: 16, lineHeight: "20px", fontWeight: 600, color }}>{label}</div>
        {detail && <div style={{ fontSize: 12, lineHeight: "16px", color: MUTED }}>{detail}</div>}
      </div>
    </div>
  );
}

/** A row inside a card: a title, a line under it, and what stands at its ends. */
export function Opt({
  icon,
  title,
  sub,
  end,
  onPress,
  onOptions,
  optionsLabel,
  okLabel,
}: {
  icon?: IconName;
  title: ReactNode;
  sub?: ReactNode;
  end?: ReactNode;
  /** The row is a button. */
  onPress?: () => void;
  onOptions?: () => void;
  optionsLabel?: string;
  okLabel?: string;
}) {
  const body = (
    <>
      {icon && (
        <span className="hydra-dim">
          <Icon name={icon} />
        </span>
      )}
      <div style={{ flex: 1, minWidth: 0 }}>
        <div className="hydra-title hydra-ell" style={{ fontSize: 14, lineHeight: "18px" }}>
          {title}
        </div>
        {sub && (
          <div className="hydra-sub" style={{ fontSize: 12, lineHeight: "16px" }}>
            {sub}
          </div>
        )}
      </div>
      {end}
      {onPress && !end && (
        <span className="hydra-dim">
          <Icon name="chevron" size={16} />
        </span>
      )}
    </>
  );
  if (!onPress && !onOptions) return <div className="hydra-opt">{body}</div>;
  const press = onPress ?? onOptions;
  return (
    <Focusable
      className="hydra-opt hydra-press"
      focusClassName="hydra-focus"
      noFocusRing
      onActivate={press}
      onClick={press}
      onOKActionDescription={okLabel}
      onOptionsButton={onOptions}
      onOptionsActionDescription={onOptions ? optionsLabel : undefined}
    >
      {body}
    </Focusable>
  );
}

/** A picture that falls back to the next address when one fails, and to an empty tile at the end. */
export function Art({ urls, style }: { urls: (string | null | undefined)[]; style: CSSProperties }) {
  // the same address twice would stop the fallback at the one that failed
  const list = Array.from(new Set(urls.filter((url): url is string => !!url)));
  const key = list.join("\n");
  const [failed, setFailed] = useState(0);
  useEffect(() => setFailed(0), [key]);
  const url = list[failed];
  const box: CSSProperties = { display: "block", flex: "none", background: "rgba(255, 255, 255, 0.06)", ...style };
  if (!url) return <div style={box} />;
  return <img src={url} alt="" style={{ ...box, objectFit: "cover" }} onError={() => setFailed((n) => n + 1)} />;
}

/** A line that asks for the player's attention, inside a card. */
export function Note({ title, children }: { title?: string; children?: ReactNode }) {
  return (
    <div
      style={{
        display: "flex",
        gap: 10,
        padding: "10px 12px",
        margin: "0 12px 12px",
        borderRadius: 3,
        background: "rgba(255, 197, 110, 0.1)",
        color: ATTENTION,
        fontSize: 12,
        lineHeight: "16px",
      }}
    >
      <Icon name="warn" />
      <div style={{ minWidth: 0 }}>
        {title && <div style={{ fontWeight: 600, fontSize: 13, lineHeight: "18px" }}>{title}</div>}
        {children}
      </div>
    </div>
  );
}
