import type { EngineLook } from "../../game-engine/engine-types";
import css from "./persona-5-royal-engine.css?raw";

const locals = (...names: string[]) =>
  names.map((name) => `local("${name}")`).join(", ");

const anyWeight = "100 900";

export const persona5RoyalLook: EngineLook = {
  css,
  svg: '<svg width="0" height="0" style="position:absolute" aria-hidden="true"><defs><path id="p5s" d="M0.000 -1.000L0.247 -0.340L0.951 -0.309L0.399 0.130L0.588 0.809L0.000 0.420L-0.588 0.809L-0.399 0.130L-0.951 -0.309L-0.247 -0.340Z"/></defs></svg>',
  fonts: [
    {
      family: "P5J",
      weight: anyWeight,
      source: locals(
        "Yu Gothic UI Bold",
        "YuGothicUI-Bold",
        "Yu Gothic Bold",
        "YuGothic-Bold",
        "Hiragino Sans W8",
        "HiraginoSans-W8",
        "Meiryo Bold",
        "Noto Sans JP Bold",
        "Noto Sans CJK JP Bold"
      ),
    },
    {
      family: "P5K",
      weight: anyWeight,
      source: locals(
        "Malgun Gothic Bold",
        "MalgunGothicBold",
        "Apple SD Gothic Neo Heavy",
        "AppleSDGothicNeo-Heavy",
        "Noto Sans KR Bold",
        "Noto Sans CJK KR Bold"
      ),
    },
    {
      family: "P5S",
      weight: anyWeight,
      source: locals(
        "Microsoft YaHei Bold",
        "MicrosoftYaHei-Bold",
        "PingFang SC Semibold",
        "PingFangSC-Semibold",
        "Noto Sans SC Bold",
        "Noto Sans CJK SC Bold"
      ),
    },
    {
      family: "P5T",
      weight: anyWeight,
      source: locals(
        "Microsoft JhengHei Bold",
        "MicrosoftJhengHeiBold",
        "PingFang TC Semibold",
        "PingFangTC-Semibold",
        "Noto Sans TC Bold",
        "Noto Sans CJK TC Bold"
      ),
    },
  ],
};
