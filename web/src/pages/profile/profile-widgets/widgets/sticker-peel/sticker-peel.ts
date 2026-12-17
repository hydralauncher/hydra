import {
  alphaHull,
  createMesh,
  createTarget,
  linkProgram,
  uploadTexture,
} from "./peel-gl";
import {
  BLUR_FRAGMENT,
  BLUR_VERTEX,
  PEEL_FRAGMENT,
  PEEL_VERTEX,
} from "./peel-shaders";

const PEEL = {
  grid: 64,
  padding: 0.18,
  light: 260,
  hoverPeel: 0.45,
  direction: (133 * Math.PI) / 180,
  curl: 15,
  shine: 0.5,
  shadow: 0.6,
  back: [0.97, 0.97, 0.98],
};
const CANVAS_SCALE = 1.16;
const CANVAS_MARGIN = 36;
const MAX_PIXEL_RATIO = 2;
const MAX_TEXTURE_SIZE = 1024;
const HULL_SAMPLES = 64;
const HULL_MIN_ROWS = 8;
const HULL_ALPHA_CUTOFF = 127;
const SHADOW_OFFSET = [1.2, 2.4] as const;
const SHADOW_SLOPE = [0.28, 0.55] as const;
const SHADOW_DROP = 0.55;
const SHADOW_CAST = 0.6;
const BLUR_SIGMA_MAX = 4;
const BLUR_SIGMA_BASE = 2.5;
const BLUR_SIGMA_PER_CURL = 0.15;
const HOVER_FREQUENCY = 3;
const REST_FREQUENCY = 3.6;
const HOVER_DAMPING = 0.7;
const REST_DAMPING = 0.62;
const MAX_STEP = 1 / 30;
const MIN_STEP = 0.001;
const FIRST_STEP = 1 / 60;
const LIGHT_SMOOTHING = 0.08;
const REST_LIGHT_X = 0.45;
const REST_LIGHT_Y = 0.9;
const REST_LIGHT_Z = 1.6;
const SETTLE_EPSILON = 0.0005;
const LIGHT_EPSILON = 0.5;
const PEELED_EPSILON = 0.001;
const MS_PER_SECOND = 1000;

interface PointerLike {
  clientX: number;
  clientY: number;
}

interface Light {
  x: number;
  y: number;
  z: number;
}

interface PeelState {
  hover: boolean;
  target: Light | null;
  wake: () => void;
  pointer: (at: PointerLike) => void;
  dispose: () => void;
}

const live = new WeakMap<HTMLElement, PeelState>();
const loading = new WeakSet<HTMLElement>();
const hovered = new WeakSet<HTMLElement>();
const active = new Set<PeelState>();

const prefersReducedMotion = () =>
  window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;

async function loadSource(image: HTMLImageElement) {
  try {
    const response = await fetch(image.currentSrc || image.src, {
      mode: "cors",
      cache: "reload",
    });
    if (!response.ok) return null;
    const url = URL.createObjectURL(await response.blob());
    const source = new Image();
    source.src = url;
    try {
      await source.decode();
    } finally {
      URL.revokeObjectURL(url);
    }
    return source;
  } catch {
    return null;
  }
}

function startPeel(
  image: HTMLImageElement,
  source: HTMLImageElement
): PeelState | null {
  const host = image.parentElement;
  if (!host) return null;
  if (getComputedStyle(host).position === "static") {
    host.style.position = "relative";
  }
  const W = image.clientWidth;
  const H = image.clientHeight;
  if (!W || !H) return null;

  const canvas = document.createElement("canvas");
  canvas.setAttribute("aria-hidden", "true");
  const size = Math.ceil(
    Math.hypot(W, H) * CANVAS_SCALE + 2 * (CANVAS_MARGIN + PEEL.curl)
  );
  const dpr = Math.min(window.devicePixelRatio || 1, MAX_PIXEL_RATIO);
  canvas.width = Math.round(size * dpr);
  canvas.height = Math.round(size * dpr);
  Object.assign(canvas.style, {
    position: "absolute",
    width: `${size}px`,
    height: `${size}px`,
    maxWidth: "none",
    pointerEvents: "none",
    zIndex: "3",
    left: `${image.offsetLeft + W / 2 - size / 2}px`,
    top: `${image.offsetTop + H / 2 - size / 2}px`,
  });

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

  const iw = source.naturalWidth;
  const ih = source.naturalHeight;
  const fit = Math.min(
    1,
    MAX_TEXTURE_SIZE / (Math.max(iw, ih) * (1 + 2 * PEEL.padding))
  );
  const w0 = Math.max(1, Math.round(iw * fit));
  const h0 = Math.max(1, Math.round(ih * fit));
  const px = Math.round(w0 * PEEL.padding);
  const py = Math.round(h0 * PEEL.padding);
  const padded = document.createElement("canvas");
  padded.width = w0 + px * 2;
  padded.height = h0 + py * 2;
  const paddedContext = padded.getContext("2d", { willReadFrequently: true });
  if (!paddedContext) return null;
  let texture: WebGLTexture | null;
  try {
    paddedContext.drawImage(source, px, py, w0, h0);
    texture = uploadTexture(gl, padded);
  } catch {
    return null;
  }
  const meshX = padded.width / w0;
  const meshY = padded.height / h0;
  const texel = padded.width;
  const hull = alphaHull(
    source,
    HULL_SAMPLES,
    HULL_MIN_ROWS,
    HULL_ALPHA_CUTOFF
  );
  const first = createTarget(gl, size);
  const second = createTarget(gl, size);
  if (!first || !second) return null;
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);

  const extent = (dx: number, dy: number): [number, number] => {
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
  };

  const center = size / 2;
  const restLight = (): Light => ({
    x: center - W * REST_LIGHT_X,
    y: center - H * REST_LIGHT_Y,
    z: PEEL.light * REST_LIGHT_Z,
  });
  let amount = 0;
  let velocity = 0;
  let raf = 0;
  let last = 0;
  let dead = false;
  const light = restLight();

  const state: PeelState = {
    hover: false,
    target: null,
    dispose: () => stop(),
    wake: () => {
      if (!raf && !dead) raf = requestAnimationFrame(frame);
    },
    pointer: (at) => {
      const box = canvas.getBoundingClientRect();
      state.target = state.hover
        ? { x: at.clientX - box.left, y: at.clientY - box.top, z: PEEL.light }
        : null;
    },
  };

  const draw = () => {
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.clearColor(0, 0, 0, 0);
    gl.clearDepth(1);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    const dx = -Math.sin(PEEL.direction);
    const dy = Math.cos(PEEL.direction);
    const [s0, s1] = extent(dx, dy);
    const progress = Math.min(1, Math.max(0, amount));
    const fold = s0 + progress * (s1 - s0);
    const isPeeled = progress > PEELED_EPSILON;

    gl.useProgram(peel.program);
    gl.bindVertexArray(mesh.vao);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.uniform1i(u.uImage, 0);
    gl.uniform2f(u.uCanvas, size, size);
    gl.uniform2f(u.uMesh, W * meshX, H * meshY);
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
    gl.uniform1f(u.uTexel, texel / (W * meshX));
    gl.uniform1f(u.uLod, Math.max(0, Math.log2(texel / (W * meshX * dpr))));
    gl.uniform2f(
      u.uGlint,
      (light.x - center) / (W * meshX) + 0.5,
      (light.y - center) / (H * meshY) + 0.5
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
      gl.viewport(0, 0, canvas.width, canvas.height);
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
  };

  const hideImage = () => {
    const current = host.querySelector<HTMLImageElement>("img");
    if (current && current.style.visibility !== "hidden") {
      current.style.visibility = "hidden";
    }
  };

  const stop = () => {
    dead = true;
    cancelAnimationFrame(raf);
    canvas.remove();
    image.style.visibility = "";
    const current = host.querySelector<HTMLImageElement>("img");
    if (current) current.style.visibility = "";
    live.delete(host);
    active.delete(state);
    gl.getExtension("WEBGL_lose_context")?.loseContext();
  };

  const frame = (now: number) => {
    raf = 0;
    if (dead) return;
    if (!host.isConnected) {
      stop();
      return;
    }
    hideImage();
    const step = last
      ? Math.min(MAX_STEP, Math.max(MIN_STEP, (now - last) / MS_PER_SECOND))
      : FIRST_STEP;
    last = now;
    const goal = state.hover ? PEEL.hoverPeel : 0;
    const omega =
      2 * Math.PI * (state.hover ? HOVER_FREQUENCY : REST_FREQUENCY);
    const damping = state.hover ? HOVER_DAMPING : REST_DAMPING;
    velocity +=
      (omega * omega * (goal - amount) - 2 * damping * omega * velocity) * step;
    amount += velocity * step;
    const aim = state.target ?? restLight();
    const follow = 1 - Math.exp(-step / LIGHT_SMOOTHING);
    light.x += (aim.x - light.x) * follow;
    light.y += (aim.y - light.y) * follow;
    light.z += (aim.z - light.z) * follow;
    draw();
    const isMoving =
      Math.abs(amount - goal) > SETTLE_EPSILON ||
      Math.abs(velocity) > SETTLE_EPSILON ||
      Math.hypot(aim.x - light.x, aim.y - light.y) > LIGHT_EPSILON;
    if (isMoving) {
      raf = requestAnimationFrame(frame);
    } else {
      last = 0;
      if (!state.hover) stop();
    }
  };

  host.appendChild(canvas);
  image.style.visibility = "hidden";
  draw();
  return state;
}

function releaseAll(except?: PeelState) {
  active.forEach((state) => {
    if (state === except) return;
    state.hover = false;
    state.target = null;
    state.wake();
  });
  active.clear();
}

function engage(state: PeelState, at?: PointerLike) {
  releaseAll(state);
  state.hover = true;
  active.add(state);
  if (at) state.pointer(at);
  state.wake();
}

export function peelReset() {
  [...active].forEach((state) => state.dispose());
}

export function peelHover(host: Element, isOn: boolean, at?: PointerLike) {
  const image = host.querySelector("img");
  const owner = image?.parentElement;
  if (!isOn) {
    if (owner) hovered.delete(owner);
    releaseAll();
    return;
  }
  if (!image || !owner || !image.complete || !image.naturalWidth) return;
  if (prefersReducedMotion()) return;
  hovered.add(owner);
  const existing = live.get(owner);
  if (existing) {
    engage(existing, at);
    return;
  }
  if (loading.has(owner)) return;
  loading.add(owner);
  const point = at ? { clientX: at.clientX, clientY: at.clientY } : undefined;
  void loadSource(image).then((source) => {
    loading.delete(owner);
    if (!source || !hovered.has(owner) || !owner.isConnected) return;
    const state = startPeel(image, source);
    if (!state) return;
    live.set(owner, state);
    engage(state, point);
  });
}

export function peelMove(host: Element, at: PointerLike) {
  const owner = host.querySelector("img")?.parentElement;
  const state = owner ? live.get(owner) : undefined;
  if (!state) return;
  state.pointer(at);
  state.wake();
}
