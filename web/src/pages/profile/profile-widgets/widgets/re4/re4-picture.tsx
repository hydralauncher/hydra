import type { CSSProperties } from "react";
import pictures from "./re4-art.json";
import type { Re4View } from "./re4-widget";

interface Picture {
  width: number;
  height: number;
  widths: number[];
}

const PICTURES: Readonly<Record<string, Picture | undefined>> = pictures;
const EXTENSION = ".webp";

const copyOf = (path: string, width: number) =>
  `${path.slice(0, -EXTENSION.length)}-${width}w${EXTENSION}`;

interface Re4PictureProps {
  view: Re4View;
  path: string;
  width: number;
  height: number;
  fit?: "cover" | "contain";
  className?: string;
  style?: CSSProperties;
}

/**
 * A picture with smaller copies (`tools/widget-art.py`). `width` and `height`
 * are its box before the widget is scaled, `fit` its `object-fit`.
 */
export function Re4Picture({
  view,
  path,
  width,
  height,
  fit = "cover",
  className,
  style,
}: Readonly<Re4PictureProps>) {
  const picture = PICTURES[path];
  const src = view.art(path);
  let sizes: string | undefined;
  let srcSet: string | undefined;
  if (picture) {
    const pick = fit === "cover" ? Math.max : Math.min;
    const shown = pick(width, (height * picture.width) / picture.height);
    sizes = `${Math.ceil(shown * view.scale)}px`;
    srcSet = [
      ...picture.widths.map(
        (copy) => `${view.art(copyOf(path, copy))} ${copy}w`
      ),
      `${src} ${picture.width}w`,
    ].join(", ");
  }
  return (
    <img
      className={className}
      sizes={sizes}
      srcSet={srcSet}
      src={src}
      alt=""
      draggable={false}
      style={style}
    />
  );
}

export function Re4Cover({
  view,
  path,
  className = "re4-cover",
  style,
}: Readonly<Pick<Re4PictureProps, "view" | "path" | "className" | "style">>) {
  const { w, h } = view.box;
  return (
    <Re4Picture
      view={view}
      path={path}
      width={w}
      height={h}
      className={className}
      style={style}
    />
  );
}
