import type { EngineLook } from "../../game-engine/engine-types";
import css from "./metaphor-engine.css?raw";

export const metaphorLook: EngineLook = {
  css,
  svg: '<svg width="0" height="0" style="position:absolute" aria-hidden="true"><filter id="wob" x="-10%" y="-10%" width="120%" height="120%"><feTurbulence type="fractalNoise" baseFrequency="0.035" numOctaves="2" seed="1"></feTurbulence><feDisplacementMap in="SourceGraphic" scale="4"/></filter></svg>',
  fonts: [
    { family: "MxC", source: "url(fonts/mxc.woff2)" },
    { family: "MxB", source: "url(fonts/mxb.woff2)" },
    { family: "MxI", source: "url(fonts/mxi.woff2)" },
  ],
};
