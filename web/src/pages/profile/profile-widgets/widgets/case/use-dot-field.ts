import { useEffect, useRef, useState } from "react";
import Color from "color";
import type { CaseBackground } from "./case-settings-model";
import { DotField, type DotLook } from "./engine/dots.js";

const PLAIN: DotLook = {
  rest: [255, 255, 255, 0.16],
  lit: [255, 255, 255, 0.95],
};
const HIGHLIGHT_ALPHA = 0.62;
const LIT_MIX = 0.72;

function highlightLook(highlight: string): DotLook {
  const [red, green, blue] = Color(highlight).rgb().array();
  const lit = Color(highlight).mix(Color("#fff"), LIT_MIX).rgb().array();
  return {
    rest: [red, green, blue, HIGHLIGHT_ALPHA],
    lit: [lit[0], lit[1], lit[2], 1],
  };
}

export function useDotField(
  background: CaseBackground,
  highlight: string,
  width: number,
  height: number
) {
  const [canvas, setCanvas] = useState<HTMLCanvasElement | null>(null);
  const fieldRef = useRef<DotField | null>(null);
  const hasLookRef = useRef(false);

  useEffect(() => {
    if (!canvas || !width || !height) return;
    if (fieldRef.current) fieldRef.current.resize(width, height);
    else fieldRef.current = new DotField(canvas, { width, height });
  }, [canvas, width, height]);

  useEffect(
    () => () => {
      fieldRef.current = null;
      hasLookRef.current = false;
    },
    [canvas]
  );

  const hasSize = width > 0 && height > 0;
  useEffect(() => {
    if (!canvas || !hasSize) return;
    let look: DotLook | null = null;
    if (background === "dots") look = PLAIN;
    if (background === "highlight") look = highlightLook(highlight);
    fieldRef.current?.set(look, { instant: !hasLookRef.current });
    hasLookRef.current = true;
  }, [canvas, hasSize, background, highlight]);

  return { dotsRef: setCanvas, fieldRef };
}
