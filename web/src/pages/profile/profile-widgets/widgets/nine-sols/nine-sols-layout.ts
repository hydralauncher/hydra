import type { StatsBox } from "../slot-game/stats-widget";

const ONE_ROW_MAX_PX = 290;
const ONE_COLUMN_MAX_PX = 330;

/** The card is one row high. */
export const isRow = ({ h }: StatsBox) => h < ONE_ROW_MAX_PX;

/** The card is as narrow as one column on a desktop. */
export const isNarrow = ({ w }: StatsBox) => w < ONE_COLUMN_MAX_PX;
