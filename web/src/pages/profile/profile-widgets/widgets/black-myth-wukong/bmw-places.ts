import { chapterId, num, record, type BmwView } from "./bmw-view";

const LOAD_PICTURES: Record<number, string> = {
  10: "log_10",
  20: "log_20",
  30: "mural30w",
  40: "log_40",
  50: "log_50",
  60: "log_99",
};

export const placeOf = (view: BmwView, data: Record<string, unknown>) => {
  const shrine = view.tables.shr[num(data.shrineId)];
  const chapter = chapterId(data.chapter);
  const picture = `s${data.shrineId}`;
  return {
    shrine,
    chapter,
    name: view.T(shrine?.n) || view.T(view.tables.chap[chapter]?.n),
    picture: view.has(picture) ? picture : LOAD_PICTURES[chapter],
  };
};

export const isCompleted = (chapter: unknown) =>
  record(chapter).gameCompleted === true;
