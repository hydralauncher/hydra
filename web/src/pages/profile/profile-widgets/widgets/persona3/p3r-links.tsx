import type { CSSProperties } from "react";
import cn from "classnames";
import { mapRecords, readFlag, readNum } from "../slot-game/raw-read";
import { arcanaKey, heroName, readText } from "./p3r-data";
import {
  Dg,
  EmptyPlate,
  gameName,
  pick,
  Shards,
  Sp,
  Tip,
  useP3R,
} from "./p3r-kit";
import { Tile, tileWidth } from "./p3r-tile";
import type { P3RCardProps } from "./p3r-widget";

interface Link {
  number: number;
  arcana: string;
  name: string;
  rank: number;
  romance: boolean;
}

const CARD_RATIO = 0.709;
const TOTAL_LINKS = 22;

const bustKey = (link: Link) => {
  if (link.number === 0) return "0100";
  return `${String(link.number + 1).padStart(2, "0")}00`;
};

function grid(count: number, columns: number) {
  const tall = columns === 2;
  const wide = columns === 4;
  const room = { w: 508, h: 262, gx: 8, gy: 12, rows: 3, cap: 170 };
  if (tall)
    Object.assign(room, { w: 328, h: 276, gx: 6, gy: 8, rows: 4, cap: 160 });
  if (wide) Object.assign(room, { w: 688, h: 270, gx: 10, cap: 190 });
  let best = { columns: 1, height: 0 };
  for (let rows = 1; rows <= room.rows; rows++) {
    const perRow = Math.ceil(count / rows);
    const height = Math.min(
      (room.h - (rows - 1) * room.gy) / rows,
      (room.w - (perRow - 1) * room.gx) / perRow / CARD_RATIO,
      room.cap
    );
    if (height > best.height * (columns === 3 ? 1 : 1.06) + 0.5) {
      best = { columns: perRow, height };
    }
  }
  return { ...best, gap: `${room.gy}px ${room.gx}px` };
}

function LinkTip({ link, hero }: Readonly<{ link: Link; hero: string }>) {
  const view = useP3R();
  const addressed = (text: string) => text.split("{h}").join(hero);
  const journal = addressed(
    pick(view, view.text.links.journal[`${link.number}:${link.rank}`])
  );
  const profile = addressed(pick(view, view.text.links.profiles[link.name]));
  const role = pick(view, view.text.links.roles[link.number]);
  const name = gameName(view, link.name);
  const bust = `bu:${bustKey(link)}`;

  return (
    <Tip bare>
      <div className="kl5">
        <Shards count={6} seed={9} />
        <i className="wt5" />
        <span className="bu5">
          <Sp id={bust} h={252} />
        </span>
        <span className="bu5 s5">
          <Sp id={bust} h={252} />
        </span>
        <div className="pl5">
          <div className="ro5">
            <span>{role}</span>
          </div>
          <div className="ac5">
            <span className="tg5">
              <Sp id="ar" h={10} />
            </span>
            <span className="an5">
              <Sp id={`pa:${arcanaKey(link.arcana)}`} h={20} maxW={74} />
            </span>
            <span className="rk5">
              <Sp id="rk" h={9} />
            </span>
            <span className={cn("rs5", link.romance && "hr5")}>
              {Array.from({ length: 10 }, (_, index) => (
                <i
                  key={index}
                  className={index < link.rank ? "on" : ""}
                  style={{ "--i": index } as CSSProperties}
                >
                  <Sp id={link.romance ? "hrt" : "stv"} h={11} />
                </i>
              ))}
            </span>
          </div>
          <span className="dg5">
            <Dg value={link.rank} set="bl" h={link.rank > 9 ? 35 : 50} />
          </span>
        </div>
        {journal && <p className="jn5">{journal}</p>}
        {(profile || name !== role) && (
          <div className="nm5">
            <i />
            <b>{name}</b>
            {profile && <p>{profile}</p>}
          </div>
        )}
      </div>
    </Tip>
  );
}

export function LinksCard({ data, size }: Readonly<P3RCardProps>) {
  const view = useP3R();
  const links = mapRecords<Link>(data.links, (item) => {
    const arcana = readText(item, "arcana");
    const number = view.text.arcana.indexOf(arcanaKey(arcana));
    const rank = Math.min(10, readNum(item, "rank"));
    return number >= 0 && rank > 0
      ? {
          number,
          arcana,
          name: readText(item, "name"),
          rank,
          romance: readFlag(item, "romance"),
        }
      : null;
  });
  const narrow = size.w === 2;
  const hero = heroName(view, data.name, false);
  const title = view.t("widget_p3r_links");

  if (!links.length) {
    return (
      <Tile
        size={size}
        name="links"
        className="bl e0"
        summary={view.t("widget_p3r_empty_links")}
        bg={
          <>
            <i className="spl" />
            <i className="sw" />
          </>
        }
      >
        <span className="lt">
          <Sp id="sl:title" h={46} maxW={tileWidth(size.w) - 90} />
        </span>
        <span className="lb">0/{TOTAL_LINKS}</span>
        <div className="lfn">
          {[-3, -2, -1, 0, 1, 2, 3].map((spread) => (
            <span
              key={spread}
              style={
                { "--k": spread, "--m": Math.abs(spread) } as CSSProperties
              }
            >
              <Sp id="tc:b" h={narrow ? 130 : 170} />
            </span>
          ))}
        </div>
        <EmptyPlate
          text={view.t("widget_p3r_empty_links")}
          max={tileWidth(size.w) - 90}
        />
      </Tile>
    );
  }

  const top = Math.max(...links.map((link) => link.rank));
  const single = links.filter((link) => link.rank === top).length === 1;
  const maxed = links.filter((link) => link.rank >= 10).length;
  const best = grid(links.length, size.w);
  const height = Math.floor(best.height);
  const width = Math.round(height * CARD_RATIO);

  return (
    <Tile
      size={size}
      name="links"
      className="bl"
      summary={`${title} ${links.length}/${TOTAL_LINKS}`}
      interactive
      bg={
        <>
          <i className="spl" />
          <i className="sw" />
        </>
      }
    >
      <span className="lt">
        <Sp id="sl:title" h={narrow ? 32 : 46} />
      </span>
      <span className="lb">
        {links.length}/{TOTAL_LINKS} · MAX {maxed}
      </span>
      <div
        className="lcs"
        style={{
          gap: best.gap,
          gridTemplateColumns: `repeat(${best.columns}, ${width}px)`,
        }}
      >
        {links.map((link, index) => (
          <div
            key={link.number}
            className={cn(
              "lc p3r-host",
              single && top < 10 && link.rank === top && "top",
              link.rank >= 10 && "mx"
            )}
            tabIndex={0}
            aria-label={`${gameName(view, link.name)}, ${link.rank}`}
            style={{ "--i": index, width, height } as CSSProperties}
          >
            <span className="lci">
              <Sp id={`tc:${link.number}`} h={height} />
              <i className="lsh" />
            </span>
            <LinkTip link={link} hero={hero} />
          </div>
        ))}
      </div>
    </Tile>
  );
}
