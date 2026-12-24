const WIDTH = 128;
const HEIGHT = 64;
const STRENGTH = 0.2;
const REACH_X = 0.9;
const REACH_Y = 1.2;
const FADE_END = 0.7;

export function hoverLight(color: string): string | undefined {
  const canvas = document.createElement("canvas");
  canvas.width = WIDTH;
  canvas.height = HEIGHT;
  const context = canvas.getContext("2d");
  if (!context) return undefined;
  context.globalAlpha = STRENGTH;
  context.fillStyle = color;
  context.fillRect(0, 0, WIDTH, HEIGHT);
  context.globalAlpha = 1;
  context.globalCompositeOperation = "destination-in";
  context.setTransform(WIDTH * REACH_X, 0, 0, HEIGHT * REACH_Y, 0, HEIGHT);
  const fade = context.createRadialGradient(0, 0, 0, 0, 0, 1);
  fade.addColorStop(0, "#000");
  fade.addColorStop(FADE_END, "transparent");
  context.fillStyle = fade;
  context.fillRect(0, -1, 2, 1);
  return `url(${canvas.toDataURL()})`;
}
