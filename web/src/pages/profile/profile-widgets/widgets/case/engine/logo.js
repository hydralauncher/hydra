// The game's logo as a caption. LaunchBox logos have empty borders of any size,
// and some are dark ink that vanishes on a dark page, so look before using one.

const GROUND = 0.006; // luminance of #121212
const channel = (v) => (v / 255) ** 2.2;

/**
 * Cuts off the empty border and measures the ink.
 * light: the share of the ink with a contrast of 3:1 or more on a dark page.
 */
export function readLogo(image) {
  const small = Math.min(1, 400 / Math.max(image.width, image.height)),
    w = Math.max(1, Math.round(image.width * small)),
    h = Math.max(1, Math.round(image.height * small)),
    look = document.createElement("canvas");
  look.width = w;
  look.height = h;
  const x = look.getContext("2d", { willReadFrequently: true });
  x.imageSmoothingQuality = "high";
  x.drawImage(image, 0, 0, w, h);
  const { data } = x.getImageData(0, 0, w, h);
  let [left, top, right, bottom] = [w, h, 0, 0],
    ink = 0,
    lit = 0;
  for (let i = 0; i < w * h; i++) {
    const a = data[i * 4 + 3] / 255;
    if (a < 0.1) continue;
    const col = i % w,
      row = (i - col) / w,
      y =
        0.2126 * channel(data[i * 4]) +
        0.7152 * channel(data[i * 4 + 1]) +
        0.0722 * channel(data[i * 4 + 2]);
    left = Math.min(left, col);
    right = Math.max(right, col + 1);
    top = Math.min(top, row);
    bottom = Math.max(bottom, row + 1);
    ink += a;
    if ((y + 0.05) / (GROUND + 0.05) > 3) lit += a;
  }
  if (!ink) return null;
  const canvas = document.createElement("canvas"),
    cut = [left, top, right - left, bottom - top].map((v) => v / small);
  canvas.width = Math.round(cut[2]);
  canvas.height = Math.round(cut[3]);
  canvas
    .getContext("2d")
    .drawImage(image, ...cut, 0, 0, canvas.width, canvas.height);
  return {
    canvas,
    width: canvas.width,
    height: canvas.height,
    light: lit / ink,
  };
}

/**
 * The size to draw a logo at inside width × height, or null when it does not
 * fit: too dark to see, or so square that its words would be too small.
 * Wide and tall logos get about the same area, so they look equally big.
 */
export function fitLogo(logo, width, height) {
  if (!logo || logo.light < 0.33) return null;
  const { width: w, height: h } = logo,
    s = Math.min(
      width / w,
      height / h,
      Math.sqrt((height * height * 2.8) / (w * h))
    );
  return w * s < 76
    ? null
    : { width: Math.round(w * s), height: Math.round(h * s) };
}
