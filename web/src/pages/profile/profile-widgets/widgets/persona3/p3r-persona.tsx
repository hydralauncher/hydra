import {
  useState,
  useEffect,
  useRef,
  type CSSProperties,
  type KeyboardEvent,
} from "react";
import cn from "classnames";
import { mapRecords } from "../slot-game/raw-read";
import { arcanaIndex, arcanaKey } from "./p3r-data";
import { readPersona, type Persona } from "./p3r-fighters";
import { Dg, EmptyPlate, Fit, gameName, Shards, Sp, useP3R } from "./p3r-kit";
import { LoreTip, PersonaSheet } from "./p3r-persona-parts";
import { Tile } from "./p3r-tile";
import type { P3RCardProps } from "./p3r-widget";

const LISTED = 12;

function Figure({ persona }: Readonly<{ persona: Persona }>) {
  const view = useP3R();
  const video = useRef<HTMLVideoElement>(null);
  const slug = view.text.personas.videos[persona.name];
  const source = slug ? view.art.src(`pv-${slug}`) : undefined;

  useEffect(() => {
    const element = video.current;
    if (!element) return;
    const observer = new IntersectionObserver((entries) => {
      if (entries[entries.length - 1].isIntersecting) {
        element.play()?.catch(() => undefined);
      } else element.pause();
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [source]);

  return (
    <>
      {source ? (
        <video
          key={source}
          ref={video}
          className="p4v"
          src={source}
          poster={view.art.src(`pp-${slug}`)}
          muted
          loop
          playsInline
          preload="auto"
        />
      ) : (
        <span className="p4t">
          <Sp id={`tc:${arcanaIndex(view, persona.arcana)}`} h={196} />
        </span>
      )}
      <span className="p4w">
        <Sp id={`phr:${arcanaKey(persona.arcana)}`} h={86} maxW={150} />
      </span>
    </>
  );
}

const DENSE_STOCK = 10;
const BUSY_STOCK = 7;
const ROW_HEIGHT = { dense: 20, busy: 22, roomy: 25 };

const rowHeight = (count: number) => {
  if (count > DENSE_STOCK) return ROW_HEIGHT.dense;
  return count > BUSY_STOCK ? ROW_HEIGHT.busy : ROW_HEIGHT.roomy;
};

export function PersonaCard({ data, size }: Readonly<P3RCardProps>) {
  const view = useP3R();
  const [chosen, setChosen] = useState(0);
  const list = useRef<HTMLDivElement>(null);
  const stock = mapRecords<Persona>(data.stock, readPersona).slice(0, LISTED);
  const selected = Math.min(chosen, Math.max(0, stock.length - 1));
  const bg = (
    <>
      <i className="p4a" />
      <i className="p4c" />
      <i className="p4d" />
      <Shards count={9} seed={17} />
    </>
  );
  const header = (
    <span className="p4h">
      <Sp id="pwd" h={45} />
    </span>
  );

  if (!stock.length) {
    return (
      <Tile
        size={size}
        name="pers4"
        phone={size.w === 4}
        className="e0"
        summary={view.t("widget_p3r_empty_stock")}
        bg={bg}
      >
        {header}
        <div className="p4e">
          {[0, 1, 2, 3, 4, 5, 6].map((index) => (
            <i key={index} style={{ "--i": index } as CSSProperties} />
          ))}
        </div>
        <span className="p4q">
          <Sp id="tc:b" h={190} />
        </span>
        <div className="p4i">
          <PersonaSheet persona={null} />
        </div>
        <EmptyPlate text={view.t("widget_p3r_empty_stock")} max={300} />
      </Tile>
    );
  }

  const onKeyDown = (event: KeyboardEvent) => {
    let step = 0;
    if (event.key === "ArrowDown") step = 1;
    else if (event.key === "ArrowUp") step = -1;
    if (!step) return;
    event.preventDefault();
    const next = Math.max(0, Math.min(stock.length - 1, selected + step));
    setChosen(next);
    list.current?.querySelectorAll("button")[next]?.focus();
  };

  return (
    <Tile
      size={size}
      name="pers4"
      phone={size.w === 4}
      style={{ "--h": `${rowHeight(stock.length)}px` } as CSSProperties}
      summary={stock
        .map((persona) => `${gameName(view, persona.name)} ${persona.level}`)
        .join(", ")}
      interactive
      bg={bg}
    >
      {header}
      <div className="p4g">
        <Figure persona={stock[selected]} />
      </div>
      <div className="p4l" ref={list}>
        {stock.map((persona, index) => (
          <button
            key={`${persona.id}-${index}`}
            type="button"
            className={cn("p3r-host", index === selected && "on")}
            aria-pressed={index === selected}
            tabIndex={index === selected ? 0 : -1}
            style={{ "--i": index } as CSSProperties}
            onClick={() => setChosen(index)}
            onKeyDown={onKeyDown}
          >
            <span className="p4x">
              <Fit max={54}>
                <Sp id={`pa:${arcanaKey(persona.arcana)}`} h={12} />
              </Fit>
            </span>
            <em>{view.t("widget_p3r_level_short")}</em>
            <Dg value={persona.level} set="pd" h={17} />
            <Fit as="b" max={96}>
              {gameName(view, persona.name)}
            </Fit>
            <LoreTip persona={persona} />
          </button>
        ))}
      </div>
      <div className="p4i">
        <PersonaSheet persona={stock[selected]} />
      </div>
    </Tile>
  );
}
