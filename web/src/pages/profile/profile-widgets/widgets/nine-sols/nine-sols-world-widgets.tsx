import { Picture } from "../slot-game/stats-parts";
import { ownedOf, readIds } from "./nine-sols-data";
import { Head, Note } from "./nine-sols-parts";
import { nineSolsWidget } from "./nine-sols-widget";

const NODES_SIDE_MIN_PX = 500;
const NODE_STEP_PX = 20;
const MIN_RECORD_TILE_PX = 108;
const RECORD_GAP_PX = 6;
const MIN_RECORD_TILES = 2;

export const NineSolsNodesWidget = nineSolsWidget({
  type: "g_nine_sols_nodes",
  needsNames: true,
  read: (data, names) => {
    const ids = readIds(data.ids);
    const areas = names.nodes.map(([name, nodes]) => ({
      name,
      all: nodes.length,
      found: nodes.filter((id) => ids.has(id)).length,
    }));
    const total = areas.reduce((sum, { found }) => sum + found, 0);
    const all = areas.reduce((sum, area) => sum + area.all, 0);
    return total ? { areas, total, all } : null;
  },
  summary: ({ areas, total, all }, { t }) =>
    [
      t("widget_nine_sols_nodes_summary", { total, all }),
      ...areas.map((area) => `${area.name}: ${area.found}/${area.all}.`),
    ].join(" "),
  render: ({ areas, total, all }, view) => {
    const { box, text } = view;
    const isSide = box.w >= NODES_SIDE_MIN_PX;
    const headWidth = isSide ? 224 : box.w - 32;
    const listWidth = isSide ? box.w - headWidth - 36 : box.w - 32;
    const mostNodes = Math.max(...areas.map((area) => area.all));
    const nameWidth = listWidth - mostNodes * NODE_STEP_PX - 8;
    return (
      <>
        <Picture view={view} id="ui/roots" className="nine-sols-nodes__map" />
        <div
          className={
            isSide
              ? "nine-sols-split"
              : "nine-sols-split nine-sols-split--stack"
          }
        >
          <Head
            width={headWidth}
            size={160}
            isRow={!isSide}
            figure={text.number(total)}
            label={text.t("widget_nine_sols_root_nodes")}
            note={text.t("widget_nine_sols_of", { all })}
          />
          <div className="nine-sols-nodes__list" style={{ width: listWidth }}>
            {areas.map((area) => (
              <span key={area.name} className="nine-sols-nodes__area">
                <Note width={nameWidth} size={18}>
                  {area.name}
                </Note>
                <span
                  className="nine-sols-nodes__marks"
                  style={{ width: mostNodes * NODE_STEP_PX }}
                >
                  {Array.from({ length: area.all }, (_, index) => (
                    <i
                      key={index}
                      className={index < area.found ? "is-lit" : undefined}
                    />
                  ))}
                </span>
              </span>
            ))}
          </div>
        </div>
      </>
    );
  },
});

export const NineSolsDatabaseWidget = nineSolsWidget({
  type: "g_nine_sols_database",
  needsNames: true,
  read: (data, names) => ownedOf(data.ids, names.records),
  summary: ({ owned, total }, { t }) =>
    t("widget_nine_sols_database_summary", { total, all: owned.length }),
  render: ({ owned, total }, view) => {
    const { art, box, isWide, names, text } = view;
    const headWidth = isWide ? Math.min(224, box.w * 0.24) : 130;
    const area = box.w - headWidth - 34;
    const count = Math.max(
      MIN_RECORD_TILES,
      Math.floor((area + RECORD_GAP_PX) / (MIN_RECORD_TILE_PX + RECORD_GAP_PX))
    );
    const tileWidth = (area + RECORD_GAP_PX) / count - RECORD_GAP_PX;
    const found = names.records
      .filter(([id], index) => owned[index] && art.item(`record/${id}`))
      .slice(-count);
    return (
      <div className="nine-sols-split">
        <Head
          width={headWidth}
          size={70}
          figure={`${total}/${owned.length}`}
          label={text.t("widget_nine_sols_records_found")}
        />
        <div className="nine-sols-records" style={{ gap: RECORD_GAP_PX }}>
          {Array.from({ length: count }, (_, index) => (
            <span
              key={found[index]?.[0] ?? index}
              className="nine-sols-records__tile"
              style={{ width: tileWidth }}
            >
              {found[index] && (
                <Picture view={view} id={`record/${found[index][0]}`} />
              )}
            </span>
          ))}
        </div>
      </div>
    );
  },
});
