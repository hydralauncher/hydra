import { useEffect, useRef, type CSSProperties } from "react";
import { useP3R } from "./p3r-kit";
import { animatePortrait } from "./portrait-renderer";

export function Portrait({
  member,
  x,
  eyeY,
  height,
  ghost,
  order,
}: Readonly<{
  member: number;
  x: number;
  eyeY: number;
  height: number;
  ghost: number;
  order: number;
}>) {
  const { art, text } = useP3R();
  const ref = useRef<HTMLCanvasElement>(null);
  const url = art.src(`pt${member}`);
  const shape = text.portraits[String(member)];
  const drawn = shape ? height / shape[3] : 0;
  const width = shape ? drawn * shape[0] : 0;

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas || !url || !shape) return;
    return animatePortrait(canvas, url, member, shape, order);
  }, [url, shape, member, order, width, drawn]);

  if (!shape || !url) return null;
  const left = x - shape[1] * width;
  const top = eyeY - shape[2] * drawn;
  const density = Math.min(2, window.devicePixelRatio || 1);
  const box = (dx: number, dy: number) =>
    ({
      left: left + dx,
      top: top + dy,
      width,
      height: drawn,
      "--p": `url(${JSON.stringify(url)})`,
    }) as CSSProperties;

  return (
    <>
      <i className="pgh" style={box(-ghost, ghost * 0.16)} />
      <i className="pim" style={box(0, 0)}>
        <canvas
          ref={ref}
          width={Math.round(width * density)}
          height={Math.round(drawn * density)}
          style={{ width: "100%", height: "100%" }}
        />
      </i>
    </>
  );
}
