import { createBmwWidget, Pane, type CardProps } from "./bmw-widget";
import { ShrinkToFitLine, Txt, bg } from "./bmw-parts";
import { useBmw } from "./bmw-view";
import { placeOf } from "./bmw-places";

const CHAPTER_NAME_MIN_WIDTH = 300;

interface ShrineDesign {
  b: number;
  z: number;
}

function ShrineCard({ data, v }: Readonly<CardProps<ShrineDesign>>) {
  const view = useBmw();
  const place = placeOf(view, data);
  const shrineChapter = place.shrine?.c ?? 0;
  const chapter =
    view.tables.chap[shrineChapter > 1 ? shrineChapter : place.chapter];
  const title = view.t("widget_bmw_last_rest");
  const top = v.h - v.b;
  return (
    <>
      <div className="bmw-art" style={bg(view.url(place.picture))} />
      <div className="bmw-shadeB" />
      <Pane>
        <Txt x={22} y={top} w={v.w - 44} z={14.5} className="bmw-dimt">
          {title}
        </Txt>
        <ShrinkToFitLine x={22} y={top + 19} w={v.w - 44} z={v.z}>
          {place.name}
        </ShrinkToFitLine>
        <ShrinkToFitLine
          x={22}
          y={top + 24 + v.z * 1.25}
          w={v.w - 44}
          z={14.5}
          className="bmw-gold"
        >
          {view.T(chapter?.p)}
          {v.w < CHAPTER_NAME_MIN_WIDTH ? "" : ` · ${view.T(chapter?.n)}`}
        </ShrinkToFitLine>
      </Pane>
    </>
  );
}

export const BmwShrineWidget = createBmwWidget<ShrineDesign>({
  type: "g_bmw_shrine",
  variants: {
    "2x1": { w: 568, h: 168, b: 86, z: 25 },
    "2x2": { w: 568, h: 352, b: 96, z: 31 },
    "1x1": { w: 276, h: 168, b: 84, z: 20 },
  },
  tall: (height) => ({ w: 400, h: height, tall: true, b: 110, z: 26 }),
  empty: {
    icon: "tab6",
    title: "widget_bmw_save_empty",
    hint: "widget_bmw_save_empty_hint",
    background: "bg_smoke",
  },
  isEmpty: () => false,
  Card: ShrineCard,
});
