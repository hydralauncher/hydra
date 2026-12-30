import { useContext, type CSSProperties } from "react";
import cn from "classnames";
import { userProfileContext } from "@renderer/context";
import {
  clockOf,
  hoursOf,
  num,
  readAttributes,
  readLifePath,
  type Attribute,
  type LifePath,
} from "./cyberpunk-data";
import { Frame, Icon, Img, Title, cssUrl, useCell } from "./cyberpunk-parts";
import { cyberpunkWidget, type CyberpunkView } from "./cyberpunk-widget";
import { isRecord } from "../slot-game/slot-section";

const LIFE_ICONS: Record<LifePath, string> = {
  corpo: "ui/LifepathCorpo1",
  nomad: "ui/LifepathNomad1",
  street_kid: "ui/LifepathStreetKid1",
};

function LifeMark({
  view,
  path,
  size,
}: Readonly<{ view: CyberpunkView; path: LifePath; size: number }>) {
  return <Icon view={view} id={LIFE_ICONS[path]} width={size} />;
}

interface Scan {
  level: number | null;
  streetCred: number | null;
  lifePath: LifePath | null;
  attributes: Attribute[];
  gigs: number | null;
  activities: number | null;
}

const LEVELS_PER_STAR = 12;
const STARS = [1, 2, 3, 4, 5];

function Weakness({
  view,
  attribute,
  color,
  skull = false,
  big,
}: Readonly<{
  view: CyberpunkView;
  attribute: Attribute;
  color: string;
  skull?: boolean;
  big: boolean;
}>) {
  return (
    <div className="cp-tri">
      <div
        style={{
          position: "relative",
          width: big ? 36 : 30,
          height: big ? 31 : 26,
          color,
        }}
      >
        <svg viewBox="0 0 36 31" aria-hidden="true">
          <polygon
            points="18,1.5 34.5,29.5 1.5,29.5"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.8"
          />
        </svg>
        <Icon
          view={view}
          id={skull ? "ui/symbol_skull" : `attr/${attribute.icon}`}
          width={big ? 15 : 13}
          style={{
            position: "absolute",
            left: "50%",
            bottom: big ? 4 : 3,
            transform: "translateX(-50%)",
          }}
        />
      </div>
      <span className="n" style={{ fontSize: big ? 17 : 14, color }}>
        {attribute.value}
      </span>
    </div>
  );
}

function ScanBody({
  view,
  scan,
}: Readonly<{ view: CyberpunkView; scan: Scan }>) {
  const { w, h } = useCell();
  const { userProfile } = useContext(userProfileContext);
  const { t } = view.text;
  const big = h >= 3 || w === 2;
  const sorted = [...scan.attributes].sort((a, b) => a.value - b.value);
  const strong = sorted.at(-1);
  const weak = sorted.slice(0, 3);
  const stars = Math.max(
    1,
    Math.min(5, Math.ceil((scan.level ?? 1) / LEVELS_PER_STAR))
  );
  const label = (text: string, color = "var(--grey)") => (
    <div className="u" style={{ fontSize: big ? 14 : 12, color }}>
      {text}
    </div>
  );
  const head = (
    <>
      {label(t("widget_cyberpunk_scan_results"))}
      <div
        className="u cp-scan-name"
        style={{ fontSize: big ? 30 : 24, marginBottom: big ? 8 : 4 }}
      >
        {userProfile?.displayName ?? "V"}
      </div>
      {scan.lifePath && (
        <>
          {label(t("widget_cyberpunk_affiliation"))}
          <div
            className="u cy cp-row"
            style={{
              fontSize: big ? 20 : 17,
              margin: `2px 0 ${big ? 10 : 6}px`,
            }}
          >
            <LifeMark view={view} path={scan.lifePath} size={big ? 20 : 16} />
            {t(`widget_cyberpunk_life_${scan.lifePath}`)}
          </div>
        </>
      )}
    </>
  );
  const wanted = (width: number, height: number) => (
    <div className="cp-wanted" style={{ width, height }}>
      <Icon
        view={view}
        id="ui/bounty_shadow"
        width={(height * 173) / 224}
        height={height}
        style={{
          position: "absolute",
          left: "50%",
          top: 0,
          transform: "translateX(-50%)",
          opacity: 0.38,
        }}
      />
      <div className="u glow" style={{ fontSize: big ? 15 : 12 }}>
        {t("widget_cyberpunk_wanted")}
      </div>
      <Icon
        view={view}
        id="ui/boutny_ncpd_small"
        width={big ? 46 : 36}
        height={(big ? 46 : 36) * (35 / 78)}
        style={{ position: "absolute", left: 0, bottom: 0 }}
      />
      <Icon
        view={view}
        id="ui/fluff_triangle"
        width={big ? 56 : 44}
        height={(big ? 56 : 44) * (29 / 122)}
        style={{ position: "absolute", right: 0, bottom: 2, opacity: 0.55 }}
      />
    </div>
  );
  const reward = (
    <div className="cp-col" style={{ gap: 2 }}>
      {label(t("widget_cyberpunk_reward"))}
      <div className="n gr" style={{ fontSize: big ? 24 : 19, lineHeight: 1 }}>
        SC {scan.streetCred ?? 0}
      </div>
      <div style={{ height: big ? 8 : 4 }} />
      {label(t("widget_cyberpunk_bounty_class"))}
      <div className="cp-row" style={{ gap: 1 }}>
        {STARS.map((star) => (
          <Icon
            key={star}
            view={view}
            id={star <= stars ? "ui/star_bg" : "ui/star_fg"}
            width={big ? 22 : 17}
            className="cy"
            style={{ opacity: star <= stars ? 1 : 0.8 }}
          />
        ))}
      </div>
    </div>
  );
  const wantedFor = scan.gigs !== null && (
    <>
      {label(t("widget_cyberpunk_wanted_for"))}
      <div
        className="wh"
        style={{ fontSize: big ? 16 : 14, margin: `2px 0 ${big ? 10 : 6}px` }}
      >
        {t("widget_cyberpunk_wanted_jobs", {
          gigs: scan.gigs,
          activities: scan.activities ?? 0,
        })}
      </div>
    </>
  );
  const ability = strong && (
    <>
      {label(t("widget_cyberpunk_abilities"))}
      <div className="cp-row" style={{ margin: `4px 0 ${big ? 10 : 6}px` }}>
        <span className="pnl cy cp-ability">
          <Icon view={view} id={`attr/${strong.icon}`} width={18} />
        </span>
        <span className="u cy" style={{ fontSize: big ? 15 : 14 }}>
          {t(`widget_cyberpunk_attr_${strong.id}`)} {strong.value}
        </span>
      </div>
    </>
  );
  const resistances = strong && (
    <div className="cp-spread">
      <div>
        {label(t("widget_cyberpunk_weak_to"), "var(--green)")}
        <div className="cp-row" style={{ gap: 6, marginTop: 4 }}>
          {weak.map((attribute) => (
            <Weakness
              key={attribute.id}
              view={view}
              attribute={attribute}
              color="#1ded83"
              big={big}
            />
          ))}
        </div>
      </div>
      <div style={{ textAlign: "right" }}>
        {label(t("widget_cyberpunk_resistant_to"))}
        <div
          className="cp-row"
          style={{ justifyContent: "flex-end", marginTop: 4 }}
        >
          <Weakness
            view={view}
            attribute={strong}
            color="#ff6158"
            skull
            big={big}
          />
        </div>
      </div>
    </div>
  );
  const foot = (
    <div className="cp-scan-foot">
      <Icon
        view={view}
        id="ui/fluff_F"
        width={big ? 64 : 52}
        height={(big ? 64 : 52) * (52 / 191)}
        style={{ opacity: 0.55 }}
      />
      <span className="u" style={{ fontSize: big ? 15 : 13 }}>
        Kiroshi
      </span>
    </div>
  );
  let body = (
    <>
      {head}
      {label(t("widget_cyberpunk_database"))}
      <div className="cp-row" style={{ gap: 10, margin: "4px 0 10px" }}>
        {wanted(104, 104)}
        {reward}
      </div>
      {wantedFor}
      {ability}
      {resistances}
      {foot}
    </>
  );
  if (w === 2) {
    body = (
      <div className="cp-scan-columns">
        <div className="cp-col">
          {head}
          {label(t("widget_cyberpunk_database"))}
          <div style={{ margin: "4px 0 8px" }}>{wanted(220, 96)}</div>
          {wantedFor}
        </div>
        <div className="cp-col">
          {reward}
          <div style={{ height: 14 }} />
          {ability}
          {resistances}
          {foot}
        </div>
      </div>
    );
  } else if (h === 2) {
    body = (
      <>
        {head}
        <div
          className="cp-row"
          style={{ gap: 10, alignItems: "flex-start", marginBottom: 6 }}
        >
          {wanted(104, 72)}
          {reward}
        </div>
        {resistances}
        {foot}
      </>
    );
  }
  return (
    <Frame view={view} kind="sc" marks={false}>
      <div className="snug">
        <div
          style={{
            padding: `${big ? 14 : 9}px ${big ? 14 : 11}px ${big ? 8 : 6}px`,
          }}
        >
          {body}
        </div>
      </div>
    </Frame>
  );
}

export const CyberpunkScanWidget = cyberpunkWidget<Scan>({
  type: "g_cyberpunk_scan",
  minWidth: (size) => (size.w === 1 ? 200 : 520),
  read: (data) => {
    const attributes = readAttributes(data.attributes);
    const level = num(data.level);
    if (level === null && attributes.length === 0) return null;
    return {
      level,
      streetCred: num(data.streetCred),
      lifePath: readLifePath(data.lifePath),
      attributes,
      gigs: num(data.gigs),
      activities: num(data.activities),
    };
  },
  summary: (scan, { t }) =>
    t("widget_cyberpunk_scan_summary", {
      level: scan.level ?? 0,
      streetCred: scan.streetCred ?? 0,
    }),
  render: (scan, view) => <ScanBody view={view} scan={scan} />,
});

interface Stats {
  level: number | null;
  streetCred: number | null;
  lifePath: LifePath | null;
  seconds: number | null;
  attributes: Attribute[];
}

const CRED_MARKS = [5, 10, 15, 20, 25, 30, 35, 40, 50];
const MAX_LEVEL = 60;
const MAX_CRED = 50;

function Meter({
  value,
  label,
  note,
  share,
  color,
}: Readonly<{
  value: number;
  label: string;
  note: string;
  share: number;
  color: string;
}>) {
  return (
    <div
      className="cp-meter"
      style={{ color, textShadow: `0 0 8px ${color}66` }}
    >
      <div className="cp-meter__row">
        <b className="n">{value}</b>
        <span className="u">{label}</span>
        <span className="n u">{note}</span>
      </div>
      <div
        className="cp-meter__bar"
        style={{
          background: `linear-gradient(90deg,${color} ${share}%,${color}33 0)`,
        }}
      />
      <div className="n cp-meter__share">{share}%</div>
    </div>
  );
}

const SHORT_STATS = 420;
const TALL_STATS = 520;

function StatsBody({
  view,
  stats,
}: Readonly<{ view: CyberpunkView; stats: Stats }>) {
  const { w } = useCell();
  const { t } = view.text;
  const wide = w === 2 || view.box.h < SHORT_STATS;
  const rows = (
    <div className="cp-col" style={{ gap: 5 }}>
      <Img
        view={view}
        id="cell2/m_proto"
        style={{ width: 132, opacity: 0.75, marginBottom: 4 }}
      />
      {stats.attributes.map((attribute) => (
        <div
          key={attribute.id}
          className="rw2"
          style={{ height: wide ? 44 : 36, fontSize: 16 }}
        >
          <span>{t(`widget_cyberpunk_attr_${attribute.id}`)}</span>
          <b className="n" style={{ fontSize: 18 }}>
            {attribute.value}
          </b>
        </div>
      ))}
    </div>
  );
  const progress = (
    <div className="cp-col" style={{ gap: 9 }}>
      <div className="rl" style={{ opacity: 0.6 }} />
      <div className="u cp-playtime">
        {stats.seconds !== null && (
          <>
            {t("widget_cyberpunk_total_play_time")}{" "}
            <span className="cn n">{clockOf(stats.seconds)}</span>
            <br />
          </>
        )}
        {stats.lifePath && (
          <span className="cp-row" style={{ display: "inline-flex" }}>
            {t(`widget_cyberpunk_life_${stats.lifePath}`)}
            <span className="cn">
              <LifeMark view={view} path={stats.lifePath} size={20} />
            </span>
          </span>
        )}
      </div>
      {stats.level !== null && (
        <Meter
          value={stats.level}
          label={t("widget_cyberpunk_level")}
          note={`/ ${MAX_LEVEL}`}
          share={Math.round((stats.level / MAX_LEVEL) * 100)}
          color="#5ef6ff"
        />
      )}
      {stats.streetCred !== null && (
        <Meter
          value={stats.streetCred}
          label={t("widget_cyberpunk_street_cred")}
          note={
            stats.streetCred >= MAX_CRED ? t("widget_cyberpunk_max_level") : ""
          }
          share={Math.round((stats.streetCred / MAX_CRED) * 100)}
          color="#1ded83"
        />
      )}
      <div className="ms n" style={{ fontSize: wide ? 14 : 13 }}>
        {CRED_MARKS.map((mark) => (
          <span
            key={mark}
            style={{ opacity: (stats.streetCred ?? 0) >= mark ? 1 : 0.35 }}
          >
            {mark}
            <br />+
          </span>
        ))}
      </div>
      <div className="rl" style={{ opacity: 0.6 }} />
    </div>
  );
  return (
    <Frame view={view} kind="v2 vs" marks={wide || view.box.h >= TALL_STATS}>
      <div
        className="pad"
        style={{
          padding: "20px 28px 18px 24px",
          gap: wide ? 26 : 22,
          ...(wide
            ? { flexDirection: "row", alignItems: "center" }
            : { justifyContent: "space-between" }),
        }}
      >
        {wide ? (
          <>
            <div style={{ flex: 1 }}>{rows}</div>
            <div style={{ flex: 1.1 }}>{progress}</div>
          </>
        ) : (
          <>
            {rows}
            {progress}
          </>
        )}
      </div>
    </Frame>
  );
}

export const CyberpunkStatsWidget = cyberpunkWidget<Stats>({
  type: "g_cyberpunk_stats",
  minWidth: (size, box) => (size.w === 2 || box.h < SHORT_STATS ? 540 : 250),
  read: (data) => {
    const attributes = readAttributes(data.attributes);
    const level = num(data.level);
    if (level === null && attributes.length === 0) return null;
    return {
      level,
      streetCred: num(data.streetCred),
      lifePath: readLifePath(data.lifePath),
      seconds: num(data.playTimeSeconds),
      attributes,
    };
  },
  summary: (stats, { t }) =>
    t("widget_cyberpunk_scan_summary", {
      level: stats.level ?? 0,
      streetCred: stats.streetCred ?? 0,
    }),
  render: (stats, view) => <StatsBody view={view} stats={stats} />,
});

const TREES = [
  { id: "body", icon: "ico_body", max: 41 },
  { id: "reflexes", icon: "ico_ref", max: 46 },
  { id: "tech", icon: "ico_tech", max: 42 },
  { id: "intelligence", icon: "ico_int", max: 47 },
  { id: "cool", icon: "ico_cool", max: 51 },
] as const;

interface Tree {
  id: (typeof TREES)[number]["id"];
  icon: string;
  max: number;
  points: number;
  perks: number;
}

function TreeCell({
  view,
  tree,
  width,
  size,
}: Readonly<{
  view: CyberpunkView;
  tree: Tree;
  width: number;
  size: number;
}>) {
  return (
    <span className="pc" style={{ width, height: width * 0.6465 }}>
      <i
        className="pi"
        style={
          {
            "--p": cssUrl(view, `attr/${tree.icon}`),
            width: size * 0.8,
            height: size * 0.8,
          } as CSSProperties
        }
      />
      <b className="n" style={{ fontSize: size }}>
        {tree.points}
      </b>
    </span>
  );
}

function PerksBody({
  view,
  trees,
}: Readonly<{ view: CyberpunkView; trees: Tree[] }>) {
  const { w, h } = useCell();
  const { t } = view.text;
  const sum = trees.reduce((total, tree) => total + tree.points, 0);
  const top = trees.reduce(
    (best, tree) => (tree.points > best.points ? tree : best),
    trees[0]
  );
  const nameOf = (tree: Tree) => t(`widget_cyberpunk_tree_${tree.id}`);
  const bar = (tree: Tree) => (
    <span className="pb">
      <i
        style={{ width: `${Math.min(100, (tree.points / tree.max) * 100)}%` }}
      />
    </span>
  );
  const total = (
    <span className="cn n cp-total">
      {sum}
      <small> {t("widget_cyberpunk_spent")}</small>
    </span>
  );
  const title = <Title>{t("widget_cyberpunk_perk_points")}</Title>;
  if (w === 1 && h === 1) {
    return (
      <Frame view={view} kind="v2 pp">
        <div
          className="pad"
          style={{
            padding: "12px 20px 14px",
            gap: 4,
            alignItems: "center",
          }}
        >
          <span className="cp-spread" style={{ alignSelf: "stretch" }}>
            {title}
            {total}
          </span>
          <div className="pt1 cp-center">
            <TreeCell view={view} tree={top} width={122} size={32} />
            <span className="pn" style={{ marginTop: 3, fontSize: 14 }}>
              {nameOf(top)} <em>{t("widget_cyberpunk_top_tree")}</em>
            </span>
          </div>
        </div>
      </Frame>
    );
  }
  if (w === 1) {
    return (
      <Frame view={view} kind="v2 pp">
        <div className="pad" style={{ padding: "14px 24px 18px 18px", gap: 8 }}>
          <div className="cp-spread">
            {title}
            {total}
          </div>
          <span className="rl" />
          <div className="cp-col cp-fill">
            {trees.map((tree) => (
              <div key={tree.id} className={cn("pr", { z: !tree.points })}>
                <TreeCell view={view} tree={tree} width={76} size={21} />
                <span style={{ flex: 1, minWidth: 0 }}>
                  <span className="pn" style={{ fontSize: 14 }}>
                    {nameOf(tree)}
                    <em>/ {tree.max}</em>
                  </span>
                  {bar(tree)}
                </span>
              </div>
            ))}
          </div>
        </div>
      </Frame>
    );
  }
  return (
    <Frame view={view} kind="v2 pp">
      <div className="pad" style={{ padding: "10px 28px 14px 18px", gap: 9 }}>
        <div className="cp-head">
          <Title size={18}>{t("widget_cyberpunk_perk_points")}</Title>
          <span className="rl" />
          {total}
        </div>
        <div className="cp-spread cp-fill">
          {trees.map((tree) => (
            <div
              key={tree.id}
              className={cn("pcl", { z: !tree.points })}
              title={t("widget_cyberpunk_tree_perks", {
                tree: nameOf(tree),
                count: tree.perks,
              })}
            >
              <TreeCell view={view} tree={tree} width={98} size={27} />
              <span className="pn">
                {nameOf(tree)}
                <em>/ {tree.max}</em>
              </span>
              {bar(tree)}
            </div>
          ))}
        </div>
      </div>
    </Frame>
  );
}

export const CyberpunkPerksWidget = cyberpunkWidget<Tree[]>({
  type: "g_cyberpunk_perks",
  minWidth: (size) => (size.w === 2 && size.h === 1 ? 560 : 0),
  read: (data) => {
    const found = data.trees;
    if (!isRecord(found)) return null;
    return TREES.map((tree) => {
      const value = found[tree.id];
      const entry = isRecord(value) ? value : {};
      return {
        ...tree,
        points: num(entry.points) ?? 0,
        perks: num(entry.perks) ?? 0,
      };
    });
  },
  summary: (trees, { t }) =>
    trees
      .map(
        (tree) =>
          `${t(`widget_cyberpunk_tree_${tree.id}`)}: ${tree.points}/${tree.max}`
      )
      .join(", "),
  render: (trees, view) => <PerksBody view={view} trees={trees} />,
});

const DAY_HOURS = 24;

function PlaytimeBody({
  view,
  seconds,
}: Readonly<{ view: CyberpunkView; seconds: number }>) {
  const { h } = useCell();
  const { t } = view.text;
  const short = h === 1;
  const hours = seconds / 3600;
  const days = Math.floor(hours / DAY_HOURS);
  const rest = hours - days * DAY_HOURS;
  const share = (rest / DAY_HOURS) * 100;
  const size = short ? 142 : 180;
  const icon = 26;
  const offset = size / 2 + 22;
  const mask = `${cssUrl(view, "ts/select-fill")} center/100% 100% no-repeat`;
  const hole =
    "radial-gradient(closest-side,transparent 82%,#000 83% 98%,transparent 99%)";
  const marks = [
    ["day", 0, -offset],
    ["night", 0, offset],
    ["morning", -offset, 0],
    ["evening", offset, 0],
  ] as const;
  const ring = (
    <div className="cp-ring" style={{ width: size, height: size }}>
      <div
        className="abs cp-ring__fill"
        style={{
          background: `conic-gradient(#5ef6ff ${share}%,rgba(174,59,54,.45) 0)`,
          mask,
          WebkitMask: mask,
        }}
      />
      <div
        className="abs cp-ring__rim"
        style={{
          background: `conic-gradient(from 0deg,rgba(94,246,255,.45),#5ef6ff ${share}%,rgba(120,30,40,.5) 0)`,
          mask: hole,
          WebkitMask: hole,
        }}
      />
      <div className="abs cp-ring__text">
        <span className="u" style={{ fontSize: short ? 12 : 15 }}>
          {t("widget_cyberpunk_play_time")}
        </span>
        <b className="cn n" style={{ fontSize: short ? 24 : 36 }}>
          {clockOf(seconds)}
        </b>
        <span className="n" style={{ fontSize: short ? 12 : 15 }}>
          {days > 0 && `${t("widget_cyberpunk_days", { count: days })} `}
          {Math.floor(rest)} h
        </span>
      </div>
      {!short &&
        marks.map(([name, x, y]) => (
          <Img
            key={name}
            view={view}
            id={`ts/ico-${name}`}
            className="abs"
            style={{
              width: icon,
              left: `calc(50% + ${x}px)`,
              top: `calc(50% + ${y}px)`,
              transform: "translate(-50%,-50%)",
            }}
          />
        ))}
    </div>
  );
  return (
    <Frame view={view} kind="v2 pl">
      <div
        className="abs cp-row"
        style={{ inset: 0, gap: 12, justifyContent: "center" }}
      >
        {short && (
          <div className="cp-col" style={{ gap: 18, alignItems: "center" }}>
            <Img view={view} id="ts/ico-day" style={{ width: 22 }} />
            <Img view={view} id="ts/ico-night" style={{ width: 17 }} />
          </div>
        )}
        {ring}
      </div>
    </Frame>
  );
}

export const CyberpunkPlaytimeWidget = cyberpunkWidget<number>({
  type: "g_cyberpunk_playtime",
  minWidth: (size) => (size.w === 1 ? 185 : 0),
  read: (data) => num(data.playTimeSeconds),
  summary: (seconds, { t }) =>
    t("widget_cyberpunk_play_time_summary", hoursOf(seconds)),
  render: (seconds, view) => <PlaytimeBody view={view} seconds={seconds} />,
});

interface Status {
  level: number | null;
  streetCred: number | null;
  money: number | null;
}

const TICKS = [0, 1, 2, 3, 4, 5, 6, 7];

function Ticks({ share, color }: Readonly<{ share: number; color: string }>) {
  return (
    <span className="tk">
      {TICKS.map((tick) => (
        <i
          key={tick}
          style={{
            background: color,
            opacity: tick < share * TICKS.length ? 1 : 0.22,
          }}
        />
      ))}
    </span>
  );
}

function StatusBody({
  view,
  status,
}: Readonly<{ view: CyberpunkView; status: Status }>) {
  const { w } = useCell();
  const { t, number } = view.text;
  const wide = w === 3;
  const size = wide ? 42 : 28;
  const label = (text: string) => (
    <span className="lb u" style={{ fontSize: wide ? 17 : 13 }}>
      {text}
    </span>
  );
  return (
    <Frame view={view} kind="v2 hs">
      <div
        className="pad"
        style={{
          padding: `0 ${wide ? 44 : 32}px 0 ${wide ? 30 : 22}px`,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
          gap: wide ? 30 : 14,
        }}
      >
        {status.level !== null && (
          <div className="hi" style={{ color: "#5ef6ff" }}>
            <div className="hr">
              <b className="n" style={{ fontSize: size }}>
                {status.level}
              </b>
              {label(t("widget_cyberpunk_level"))}
            </div>
            <Ticks share={status.level / MAX_LEVEL} color="#5ef6ff" />
          </div>
        )}
        {status.streetCred !== null && (
          <div className="hi" style={{ color: "#1ded83" }}>
            <div className="hr">
              <b className="n" style={{ fontSize: size }}>
                {status.streetCred}
              </b>
              {label(t("widget_cyberpunk_street_cred"))}
            </div>
            <Ticks share={status.streetCred / MAX_CRED} color="#1ded83" />
          </div>
        )}
        {status.money !== null && (
          <div
            className="hi"
            style={{ color: "#ffd741" }}
            title={t("widget_cyberpunk_eurodollars")}
          >
            <div className="hr">
              <i
                className="ig"
                style={
                  {
                    "--p": cssUrl(view, "ui/icon_money"),
                    height: size * 0.6,
                    width: size * 0.6 * 1.657,
                  } as CSSProperties
                }
              />
              <b className="n" style={{ fontSize: size }}>
                {number(status.money)}
              </b>
            </div>
            <span className="tk">
              <i style={{ background: "#ffd741", opacity: 0.35 }} />
            </span>
          </div>
        )}
      </div>
    </Frame>
  );
}

export const CyberpunkStatusWidget = cyberpunkWidget<Status>({
  type: "g_cyberpunk_status",
  minWidth: (size) => (size.w === 3 ? 660 : 440),
  read: (data) => {
    const status = {
      level: num(data.level),
      streetCred: num(data.streetCred),
      money: num(data.money),
    };
    return Object.values(status).every((value) => value === null)
      ? null
      : status;
  },
  summary: (status, { t }) =>
    t("widget_cyberpunk_scan_summary", {
      level: status.level ?? 0,
      streetCred: status.streetCred ?? 0,
    }),
  render: (status, view) => <StatusBody view={view} status={status} />,
});
