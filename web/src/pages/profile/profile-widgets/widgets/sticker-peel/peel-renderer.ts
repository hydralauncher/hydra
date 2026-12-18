import {
  createMesh,
  createTarget,
  linkProgram,
  uploadTexture,
  type Point,
  type Target,
} from "./peel-gl";
import {
  BLUR_FRAGMENT,
  BLUR_VERTEX,
  PEEL_FRAGMENT,
  PEEL_VERTEX,
} from "./peel-shaders";
import type { PeelSource } from "./peel-source";

export const PEEL = {
  grid: 64,
  light: 260,
  hoverPeel: 0.45,
  direction: (133 * Math.PI) / 180,
  curl: 15,
  shine: 0.5,
  shadow: 0.6,
  back: [0.97, 0.97, 0.98],
};
const SHADOW_OFFSET = [1.2, 2.4] as const;
const SHADOW_SLOPE = [0.28, 0.55] as const;
const SHADOW_DROP = 0.55;
const SHADOW_CAST = 0.6;
const BLUR_SIGMA_MAX = 4;
const BLUR_SIGMA_BASE = 2.5;
const BLUR_SIGMA_PER_CURL = 0.15;
const PEELED_EPSILON = 0.001;
const WARM_SIZE = 64;

export interface Light {
  x: number;
  y: number;
  z: number;
}

export interface PeelFrame {
  source: PeelSource;
  size: number;
  dpr: number;
  width: number;
  height: number;
  amount: number;
  light: Light;
}

function extent(hull: Point[], frame: PeelFrame, dx: number, dy: number) {
  const { width: W, height: H } = frame;
  if (!hull.length) {
    const half = (Math.abs(dx) * W + Math.abs(dy) * H) / 2;
    return [-half, half];
  }
  let low = Infinity;
  let high = -Infinity;
  for (const [x, y] of hull) {
    const v = x * W * dx + y * H * dy;
    if (v < low) low = v;
    if (v > high) high = v;
  }
  return [low, high];
}

function createRenderer() {
  const canvas = document.createElement("canvas");
  const gl = canvas.getContext("webgl2", {
    alpha: true,
    premultipliedAlpha: true,
    antialias: true,
    depth: true,
    stencil: false,
  });
  if (!gl) return null;
  const peel = linkProgram(gl, PEEL_VERTEX, PEEL_FRAGMENT);
  const blur = linkProgram(gl, BLUR_VERTEX, BLUR_FRAGMENT);
  if (!peel || !blur) return null;
  const u = peel.uniforms;
  const bu = blur.uniforms;
  const mesh = createMesh(gl, PEEL.grid);
  const textures = new WeakMap<
    PeelSource,
    { texture: WebGLTexture; version: number }
  >();
  const targets = new Map<number, [Target, Target]>();

  const textureFor = (source: PeelSource) => {
    const known = textures.get(source);
    if (known?.version === source.version) return known.texture;
    const texture = uploadTexture(gl, source.canvas, known?.texture);
    if (!texture) return null;
    textures.set(source, { texture, version: source.version });
    return texture;
  };

  const targetsFor = (size: number) => {
    const known = targets.get(size);
    if (known) return known;
    const first = createTarget(gl, size);
    const second = createTarget(gl, size);
    if (!first || !second) return null;
    const pair: [Target, Target] = [first, second];
    targets.set(size, pair);
    return pair;
  };

  const render = (frame: PeelFrame, into?: CanvasRenderingContext2D) => {
    const { source, size, dpr, light } = frame;
    const texture = textureFor(source);
    const pair = targetsFor(size);
    if (!texture || !pair) return false;
    const [first, second] = pair;
    const pixels = Math.round(size * dpr);
    if (canvas.width !== pixels) canvas.width = pixels;
    if (canvas.height !== pixels) canvas.height = pixels;
    const meshW = frame.width * source.meshX;
    const meshH = frame.height * source.meshY;
    const texel = source.canvas.width;
    const center = size / 2;

    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, pixels, pixels);
    gl.clearColor(0, 0, 0, 0);
    gl.clearDepth(1);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    const dx = -Math.sin(PEEL.direction);
    const dy = Math.cos(PEEL.direction);
    const [s0, s1] = extent(source.hull, frame, dx, dy);
    const progress = Math.min(1, Math.max(0, frame.amount));
    const fold = s0 + progress * (s1 - s0);
    const isPeeled = progress > PEELED_EPSILON;

    gl.useProgram(peel.program);
    gl.bindVertexArray(mesh.vao);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.uniform1i(u.uImage, 0);
    gl.uniform2f(u.uCanvas, size, size);
    gl.uniform2f(u.uMesh, meshW, meshH);
    gl.uniform2f(u.uCenter, center, center);
    gl.uniform2f(u.uDir, dx, dy);
    gl.uniform1f(u.uFold, fold);
    gl.uniform1f(u.uRadius, PEEL.curl);
    gl.uniform1f(u.uAngle, 0);
    gl.uniform1f(u.uScale, 1);
    gl.uniform1f(u.uLift, 0);
    gl.uniform2f(u.uShadowOffset, SHADOW_OFFSET[0], SHADOW_OFFSET[1]);
    gl.uniform2f(u.uShadowSlope, SHADOW_SLOPE[0], SHADOW_SLOPE[1]);
    gl.uniform1i(u.uFinish, 0);
    gl.uniform3fv(u.uBack, PEEL.back);
    gl.uniform3f(u.uLight, light.x, light.y, light.z);
    gl.uniform1f(u.uShine, PEEL.shine);
    gl.uniform1f(u.uShadow, PEEL.shadow * SHADOW_DROP);
    gl.uniform1f(u.uTexel, texel / meshW);
    gl.uniform1f(u.uLod, Math.max(0, Math.log2(texel / (meshW * dpr))));
    gl.uniform2f(
      u.uGlint,
      (light.x - center) / meshW + 0.5,
      (light.y - center) / meshH + 0.5
    );
    gl.disable(gl.DEPTH_TEST);

    if (isPeeled) {
      gl.bindFramebuffer(gl.FRAMEBUFFER, first.buffer);
      gl.viewport(0, 0, first.width, first.height);
      gl.clear(gl.COLOR_BUFFER_BIT);
      gl.disable(gl.BLEND);
      gl.uniform1i(u.uPass, 2);
      gl.drawElements(gl.TRIANGLES, mesh.count, gl.UNSIGNED_SHORT, 0);
      gl.useProgram(blur.program);
      gl.uniform1i(bu.uSource, 1);
      gl.uniform1i(bu.uMode, 0);
      gl.uniform1f(
        bu.uSigma,
        Math.min(
          BLUR_SIGMA_MAX,
          (BLUR_SIGMA_BASE + PEEL.curl * BLUR_SIGMA_PER_CURL) / 2
        )
      );
      gl.activeTexture(gl.TEXTURE1);
      gl.bindFramebuffer(gl.FRAMEBUFFER, second.buffer);
      gl.bindTexture(gl.TEXTURE_2D, first.texture);
      gl.uniform2f(bu.uStep, 1 / first.width, 0);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      gl.bindFramebuffer(gl.FRAMEBUFFER, first.buffer);
      gl.bindTexture(gl.TEXTURE_2D, second.texture);
      gl.uniform2f(bu.uStep, 0, 1 / first.height);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.viewport(0, 0, pixels, pixels);
      gl.useProgram(peel.program);
      gl.activeTexture(gl.TEXTURE0);
    }

    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.uniform1i(u.uPass, 0);
    gl.drawElements(gl.TRIANGLES, mesh.count, gl.UNSIGNED_SHORT, 0);
    gl.uniform1i(u.uPass, 1);
    gl.drawElements(gl.TRIANGLES, mesh.count, gl.UNSIGNED_SHORT, 0);

    if (isPeeled) {
      gl.useProgram(blur.program);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, first.texture);
      gl.uniform1i(bu.uMode, 1);
      gl.uniform1f(bu.uStrength, PEEL.shadow * SHADOW_CAST);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      gl.useProgram(peel.program);
      gl.activeTexture(gl.TEXTURE0);
      gl.enable(gl.DEPTH_TEST);
      gl.depthFunc(gl.LESS);
      gl.uniform1i(u.uPass, 3);
      gl.drawElements(gl.TRIANGLES, mesh.count, gl.UNSIGNED_SHORT, 0);
      gl.disable(gl.DEPTH_TEST);
    }

    into?.clearRect(0, 0, into.canvas.width, into.canvas.height);
    into?.drawImage(canvas, 0, 0);
    return true;
  };

  const prepare = (source: PeelSource) =>
    render({
      source,
      size: WARM_SIZE,
      dpr: 1,
      width: WARM_SIZE / 2,
      height: WARM_SIZE / 2,
      amount: PEEL.hoverPeel,
      light: { x: 0, y: 0, z: PEEL.light },
    });

  return { canvas, render, prepare };
}

type Renderer = NonNullable<ReturnType<typeof createRenderer>>;

let shared: Renderer | null | undefined;

export function peelRenderer() {
  if (shared === undefined) {
    shared = createRenderer();
    shared?.canvas.addEventListener("webglcontextlost", () => {
      shared = undefined;
    });
  }
  return shared;
}
