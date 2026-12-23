// The case viewer: one renderer, any game. Build the plastic once per case
// type, then swap pictures.
import { RoomEnvironment } from "three/addons/environments/RoomEnvironment.js";
import { mergeGeometries } from "three/addons/utils/BufferGeometryUtils.js";
import { T, pi, V, collect, group, loadMolds } from "./kit.js";
import { PLATFORMS } from "./platforms.js";
import {
  loadImage,
  mask,
  outline,
  swatch,
  upright,
  drawSpine,
  paint,
} from "./compose.js";
import { ageCase, ageCart } from "./wear.js";
import dvdCase from "./parts/dvd-case.js";
import wiiCase from "./parts/wii-case.js";
import ps3Case from "./parts/ps3-case.js";
import ps4Case from "./parts/ps4-case.js";
import pspCase from "./parts/psp-case.js";
import jewelCase from "./parts/jewel-case.js";
import carton from "./parts/carton.js";
import nesCart from "./parts/nes-cart.js";
import snesCart from "./parts/snes-cart.js";
import n64Cart from "./parts/n64-cart.js";
import gbCart from "./parts/gb-cart.js";
import gbaCart from "./parts/gba-cart.js";
import tracedCart from "./parts/traced-cart.js";

const CASES = {
  ps2: () => dvdCase({ name: "PlayStation 2 case" }),
  gamecube: () =>
    dvdCase({ name: "GameCube case", disc: 80, memoryCard: false }),
  wii: () => wiiCase({ name: "Wii case" }),
  ps3: () => ps3Case({ name: "PlayStation 3 case" }),
  ps4: () => ps4Case({ name: "PlayStation 4 case" }),
  psp: () => pspCase({ name: "PSP case" }),
  jewel: ({ depth }) => jewelCase({ name: "Jewel case", depth }),
  carton: (size) => carton({ name: "Carton", ...size }),
};
const CARTS = {
  nes: nesCart,
  snes: snesCart,
  n64: n64Cart,
  gb: gbCart,
  gba: gbaCart,
};
const ease = (t) => t * t * (3 - 2 * t);
const clamp = (t) => Math.min(1, Math.max(0, t));
const mix = (a, b, t) => a + (b - a) * t;

// Joins every mesh that never moves on its own, one per material. Astra's
// shells have 100 to 500 parts; this leaves 10 to 30 draw calls.
function bake(root, movers) {
  root.updateMatrixWorld(true);
  const hosts = [root, ...movers],
    host = (o) => {
      while (o && !hosts.includes(o)) o = o.parent;
      return o;
    };
  const bins = new Map();
  root.traverse((o) => {
    if (!o.isMesh || !visible(o, root)) return;
    const h = host(o.parent),
      key = [h.id, o.material.id, o.renderOrder, o.castShadow].join();
    if (!bins.has(key)) bins.set(key, { h, list: [] });
    bins.get(key).list.push(o);
  });
  const made = [];
  for (const { h, list } of bins.values()) {
    const back = h.matrixWorld.clone().invert();
    const parts = list.map((o) => {
      let g = o.geometry.index ? o.geometry.toNonIndexed() : o.geometry.clone();
      for (const name of Object.keys(g.attributes))
        if (!["position", "normal", "uv"].includes(name))
          g.deleteAttribute(name);
      g.morphAttributes = {};
      const m = back.clone().multiply(o.matrixWorld);
      g.applyMatrix4(m);
      if (m.determinant() < 0) flipWinding(g);
      g.clearGroups();
      return g;
    });
    const a = new T.Mesh(
      parts.length > 1 ? mergeGeometries(parts) : parts[0],
      list[0].material
    );
    a.name = list[0].material.name;
    a.renderOrder = list[0].renderOrder;
    a.castShadow = list[0].castShadow;
    a.receiveShadow = true;
    made.push([h, a]);
  }
  const old = [];
  root.traverse((o) => o.isMesh && old.push(o));
  old.forEach((o) => {
    o.removeFromParent();
    o.geometry.dispose();
  });
  made.forEach(([h, a]) => h.add(a));
}
function visible(o, root) {
  for (; o && o !== root; o = o.parent) if (!o.visible) return false;
  return true;
}
function flipWinding(g) {
  for (const { array, itemSize } of Object.values(g.attributes))
    for (let i = 0; i < array.length; i += itemSize * 3)
      for (let k = 0; k < itemSize; k++) {
        const a = i + itemSize + k,
          b = i + itemSize * 2 + k;
        [array[a], array[b]] = [array[b], array[a]];
      }
}

/**
 * game = {
 *   title, platform, region,                  platform uses LaunchBox's name
 *   art: { front, back, spine, media, logo }  URLs; see pickArt()
 *   art.booklet                               optional scan; no scan, no booklet
 *   wear,                                     0 mint, 1 played, 2 well loved
 *   detail,                                   overrides the stage's detail
 * }
 */
export class CaseStage {
  /**
   * canvas   draw straight into this canvas. Leave it out to share one stage
   *          between many pictures: render() then returns where it drew.
   * detail   pixels per millimetre of printed art
   * stock    gives the URL of a file by name: a spine mark, a cartridge label
   *          or "molds"; null leaves it out
   * keep     how many games stay ready to show without repainting
   */
  constructor({
    canvas,
    detail = 6,
    shadows = true,
    stock = () => null,
    keep = 24,
  } = {}) {
    const renderer = new T.WebGLRenderer({
      canvas,
      antialias: true,
      alpha: true,
      powerPreference: "low-power",
      preserveDrawingBuffer: true,
    });
    renderer.shadowMap.enabled = shadows;
    renderer.shadowMap.type = T.PCFSoftShadowMap;
    this.renderer = renderer;
    this.detail = detail;
    this.stock = stock;
    this.shared = !canvas;
    this.keep = keep;
    this.shells = new Map();
    this.ready = new Map();
    this.pose = { yaw: 0.5, pitch: 0.13, open: 0 };
    this.fit = "pose";
    this.margin = 1.06;

    const scene = (this.scene = new T.Scene());
    const env = new T.PMREMGenerator(renderer);
    scene.environment = env.fromScene(new RoomEnvironment(), 0.035).texture;
    env.dispose();
    scene.environmentIntensity = 0.42;
    const key = new T.DirectionalLight(0xfffaf4, 1.5);
    key.position.set(-155, 225, 330);
    key.castShadow = shadows;
    key.shadow.mapSize.set(1024, 1024);
    Object.assign(key.shadow.camera, {
      left: -190,
      right: 190,
      top: 190,
      bottom: -190,
      near: 1,
      far: 800,
    });
    key.shadow.normalBias = 0.12;
    key.shadow.bias = -0.0003;
    const soft = new T.PointLight(0xe4eeff, 30000);
    soft.position.set(95, 142, 176);
    const strip = new T.PointLight(0xfff9f2, 16000);
    strip.position.set(-173, 112, 104);
    const fill = new T.DirectionalLight(0xe4efff, 1.1);
    fill.position.set(1, 0.6, 0.4);
    scene.add(key, soft, strip, fill);
    this.camera = new T.PerspectiveCamera(22, 1, 10, 4000);
    // yaw and pitch turn the object, so light stays put while it spins.
    this.tilt = group(scene, "Tilt");
    this.spin = group(this.tilt, "Spin");
    this.shadow = this.#contactShadow();
    this.tilt.add(this.shadow);
  }

  #contactShadow() {
    const c = document.createElement("canvas");
    c.width = c.height = 128;
    const x = c.getContext("2d");
    x.filter = "blur(11px)";
    x.fillRect(26, 26, 76, 76);
    const m = new T.MeshBasicMaterial({
      map: new T.CanvasTexture(c),
      transparent: true,
      opacity: 0.62,
      depthWrite: false,
      toneMapped: false,
    });
    const a = new T.Mesh(new T.PlaneGeometry(1, 1), m);
    a.rotation.x = -pi / 2;
    a.renderOrder = -1;
    return a;
  }

  #shell(key, make) {
    if (!this.shells.has(key)) {
      const shell = collect(make);
      const movers = [];
      shell.root.traverse((o) => o.userData.moves && movers.push(o));
      for (const k of ["left", "right", "hinge", "disc", "booklet"])
        if (shell[k]) movers.push(shell[k]);
      bake(shell.root, movers);
      this.shells.set(key, shell);
    }
    return this.shells.get(key);
  }

  /** Loads the pictures, then swaps them all in one step. */
  async show(game) {
    const ticket = (this.ticket = {});
    await this.prepare(game);
    if (ticket !== this.ticket) return false;
    return this.use(game);
  }

  /** Switches to a prepared game at once. Returns false if it is not ready. */
  use(game) {
    const set = this.ready.get(game);
    if (!set) return false;
    if (this.set === set) return true;
    // Last used goes last, so the first one is the one to drop.
    this.ready.delete(game);
    this.ready.set(game, set);
    this.spin.clear();
    this.spin.add(set.shell.root);
    if (set.pak) this.spin.add(set.pak.root);
    for (const [material, map] of set.maps) {
      if (!material.map) material.needsUpdate = true;
      material.map = map;
    }
    if (set.shell.disc) set.shell.disc.visible = set.opens;
    Object.assign(this, {
      set,
      game,
      shell: set.shell,
      pak: set.pak,
      platform: set.platform,
      opens: set.opens,
    });
    this.#layout();
    return true;
  }

  /** Paints a game's pictures and keeps them, so use() can show it later. */
  prepare(game) {
    const set = this.ready.get(game);
    if (set) return Promise.resolve(set);
    this.pending ??= new Map();
    if (!this.pending.has(game))
      this.pending.set(
        game,
        this.#paint(game).finally(() => this.pending.delete(game))
      );
    return this.pending.get(game);
  }

  async #paint(game) {
    const platform = PLATFORMS[game.platform];
    if (!platform) throw new Error("No case for " + game.platform);
    const art = game.art,
      get = (u) => (u ? (typeof u === "string" ? loadImage(u) : u) : null),
      // A case can do without these, so a broken one counts as missing.
      optional = (u) => Promise.resolve(get(u)).catch(() => null),
      [front, back, spine, media, logo, booklet] = await Promise.all([
        get(art.front),
        get(art.back),
        ...[art.spine, art.media, art.logo, art.booklet].map(optional),
        loadMolds(this.stock("molds")),
      ]);

    const shell = this.#caseFor(platform, game, front, spine),
      pak =
        media && platform.media === "cart"
          ? this.#cartFor(platform, media, game.wear)
          : null,
      pictures = { front, back, booklet },
      maps = [],
      fill = (p, source, region, under) =>
        maps.push([p.material, this.#texture(game, p, source, region, under)]);
    const spineMm = shell.prints.find((p) => p.slot === "spine").mm;
    let mark = null;
    if (!spine && platform.spine.mark) {
      const url = this.stock(platform.spine.mark[0]);
      mark = url ? await loadImage(url).catch(() => null) : null;
    }
    const spinePicture = spine
      ? upright(spine)
      : drawSpine({
          front,
          logo,
          mark,
          rule: platform.spine,
          mm: spineMm,
          title: game.title,
        });
    pictures.spine = spinePicture;

    for (const p of shell.prints) {
      if (p.slot === "disc") {
        if (!media) continue;
        const m = mask(media);
        fill(
          p,
          media,
          m.box,
          platform.case === "psp" ? "#dcdcd8" : platform.disc?.back || "#b9bdc3"
        );
      } else if (pictures[p.slot]) fill(p, pictures[p.slot]);
    }
    if (pak) {
      for (const p of pak.prints) {
        if (p.slot === "label")
          fill(p, media, crop(pak.mask.box, platform.cart.label));
        else if (p.slot === "cart") fill(p, media, pak.mask.box, pak.color);
        else if (p.slot === "labelTop") {
          const [x, y, w, h] = platform.cart.labelTop,
            s = spinePicture,
            turned = document.createElement("canvas");
          turned.width = s.height * h;
          turned.height = s.width * w;
          const c = turned.getContext("2d");
          c.translate(0, turned.height);
          c.rotate(-pi / 2);
          c.drawImage(
            s,
            x * s.width,
            y * s.height,
            w * s.width,
            h * s.height,
            0,
            0,
            turned.height,
            turned.width
          );
          fill(p, turned);
        } else {
          const url = this.stock(p.slot);
          const image = url ? await loadImage(url).catch(() => null) : null;
          if (image) fill(p, image);
          else p.material.color.set(0xd8d6d0);
        }
      }
    }
    // Only a game with a disc or cartridge scan can open.
    const set = {
      shell,
      pak,
      platform,
      maps,
      opens: Boolean(media),
      booklet: Boolean(booklet),
    };
    this.ready.set(game, set);
    for (const [old, gone] of this.ready) {
      if (this.ready.size <= this.keep) break;
      if (gone === this.set || gone === set) continue;
      this.#drop(gone);
      this.ready.delete(old);
    }
    return set;
  }

  #drop({ maps, pak }) {
    for (const [, map] of maps) map.dispose();
    pak?.root.traverse((o) => {
      if (!o.isMesh) return;
      o.geometry.dispose();
      o.material.dispose();
    });
  }

  #texture(game, p, source, region, under) {
    const canvas = paint(
      p,
      source,
      region,
      game.detail ?? this.detail,
      under,
      game.wear ?? 0,
      PLATFORMS[game.platform]
    );
    const t = new T.CanvasTexture(canvas);
    t.colorSpace = T.SRGBColorSpace;
    t.anisotropy = 8;
    return t;
  }

  #caseFor(platform, game, front, spine) {
    const wear = game.wear ?? 0;
    if (platform.case) {
      // European PlayStation cases are about 14 mm deep, not 10.
      const depth =
        platform.case === "jewel" && ["eu", "uk"].includes(game.region)
          ? 14
          : 10.1;
      return this.#shell([platform.case, depth, wear].join(), () => {
        const shell = CASES[platform.case]({ depth });
        if (wear) ageCase(shell, platform.case, wear);
        return shell;
      });
    }
    let size = { ...platform.box };
    const ratio = front.width / front.height,
      usual = size.w / size.h;
    // Japanese boxes come in other shapes. Everything else uses the real box,
    // and the scan is stretched back onto it.
    if (
      Math.abs(ratio / usual - 1) > 0.2 ||
      (game.region === "jp" && Math.abs(ratio / usual - 1) > 0.07)
    ) {
      const { long, d } = platform.japan;
      size = {
        w: Math.round(ratio > 1 ? long : long * ratio),
        h: Math.round(ratio > 1 ? long / ratio : long),
        d,
        opening: ratio > 1.15 ? "side" : "top",
      };
    }
    return this.#shell("carton" + Object.values(size).join(), () =>
      CASES.carton(size)
    );
  }

  #cartFor(platform, image, wear) {
    const rule = platform.cart,
      m = mask(image),
      ratio = m.box[2] / m.box[3];
    let modelled = Math.abs(ratio / rule.ratio - 1) < 0.07;
    if (modelled && rule.needsNotch) {
      // The Game Boy shell has a cut corner, top right.
      const [x, y, w, h] = m.cells,
        u = Math.round(x + w * 0.965),
        v = Math.round(y + h * 0.015);
      modelled = !m.on[v * m.w + u];
    }
    const color = swatch(m, modelled ? rule.swatch : [0.03, 0.4, 0.06, 0.3]);
    let pak;
    if (modelled) pak = collect(() => CARTS[rule.shell]({ shell: color }));
    else {
      const [width, depth] = rule.traced,
        height = width / ratio,
        points = outline(m) || [
          [-0.5, -0.5],
          [0.5, -0.5],
          [0.5, 0.5],
          [-0.5, 0.5],
        ];
      pak = collect(() =>
        tracedCart({
          outline: points.map(([x, y]) => [x * width, y * height]),
          width,
          height,
          depth,
          shell: color,
        })
      );
    }
    if (wear) ageCart(pak, rule.shell, wear);
    bake(pak.root, []);
    return Object.assign(pak, { mask: m, color, modelled });
  }

  /** open: 0 closed, 1 fully open. */
  #layout() {
    const { shell, pak } = this;
    if (!shell) return;
    const open = this.opens ? clamp(this.pose.open) : 0,
      t = ease(open);
    if (shell.kind === "keep") {
      const a = mix(pi / 2, 0.21, t);
      shell.left.rotation.y = a;
      shell.right.rotation.y = -a;
      shell.root.rotation.y = mix(pi / 2, 0, t);
      // Only with its own scan. It would show in the thumb notch of a closed case.
      if (shell.booklet) shell.booklet.visible = this.set.booklet && open > 0;
    } else if (shell.kind === "jewel") shell.hinge.rotation.y = -t * 2.8;
    else {
      const lift = ease(clamp(open / 0.35)),
        out = ease(clamp((open - 0.2) / 0.5)),
        settle = ease(clamp((open - 0.6) / 0.4));
      shell.open(lift);
      if (pak) {
        const [w, h, d] = shell.size,
          [cw, ch, cd] = pak.size,
          upright = shell.opening === "top";
        pak.root.visible = open > 0.02;
        // Out through the opening, then down beside the box.
        const from = upright
            ? [0, h / 2 - ch / 2 - 6, 0]
            : [w / 2 - cw / 2 - 6, 0, 0],
          mid = upright
            ? [0, h / 2 + ch / 2 + 8, 0]
            : [w / 2 + cw / 2 + 8, 0, 0],
          end = upright
            ? [w * 0.5 + cw * 0.44, -h / 2 + ch / 2, d / 2 + cd * 1.6 + 8]
            : [w * 0.5 + cw * 0.38, -h / 2 + ch / 2, d / 2 + cd * 1.5 + 10];
        pak.root.position.set(
          ...[0, 1, 2].map((i) =>
            mix(mix(from[i], mid[i], out), end[i], settle)
          )
        );
        pak.root.rotation.y = -0.18 * settle;
      }
    }
    if (pak && shell.kind === "carton" && !open) pak.root.visible = false;
  }

  #corners() {
    const list = [],
      b = new T.Box3();
    this.spin.traverse((o) => {
      if (!o.isMesh || !visible(o, this.spin)) return;
      o.geometry.boundingBox || o.geometry.computeBoundingBox();
      b.copy(o.geometry.boundingBox);
      for (let i = 0; i < 8; i++)
        list.push(
          new V(
            i & 1 ? b.max.x : b.min.x,
            i & 2 ? b.max.y : b.min.y,
            i & 4 ? b.max.z : b.min.z
          ).applyMatrix4(o.matrixWorld)
        );
    });
    return list;
  }

  #frame(w, h) {
    const { camera, pose, set } = this,
      turn = this.fit === "turn",
      key = [
        w / h,
        pose.pitch.toFixed(3),
        clamp(pose.open).toFixed(3),
        turn || pose.yaw.toFixed(3),
      ].join();
    camera.aspect = w / h;
    // Measuring every corner costs more than drawing. A turning case keeps its
    // frame, so measure only when the pitch, the lid or the shape changes.
    if (set.frameKey !== key) {
      set.frame = this.#measure(turn);
      set.frameKey = key;
    }
    const { mid, size, bottom, dist, cx, cy } = set.frame,
      e = new T.Euler();
    // The shadow lies under the case and follows its footprint.
    this.shadow.position.set(0, bottom - 0.4, 0);
    this.shadow.scale.set(
      (size.x + 16) * 1.68,
      (Math.max(size.z, 14) + 16) * 1.68,
      1
    );
    this.shadow.rotation.z = pose.yaw;
    camera.position.set(cx, cy, dist * this.margin);
    camera.lookAt(cx, cy, 0);
    camera.updateProjectionMatrix();
    camera.updateMatrixWorld();
    this.spin.position
      .copy(mid)
      .applyEuler(e.set(0, pose.yaw, 0))
      .multiplyScalar(-1);
    this.spin.rotation.y = pose.yaw;
    this.tilt.rotation.x = pose.pitch;
  }

  #measure(turn) {
    const { camera, pose } = this;
    this.tilt.rotation.x = 0;
    this.spin.rotation.y = 0;
    this.spin.position.set(0, 0, 0);
    this.tilt.updateMatrixWorld(true);
    const points = this.#corners(),
      b = new T.Box3().setFromPoints(points),
      mid = b.getCenter(new V()),
      size = b.getSize(new V());
    points.forEach((p) => p.sub(mid));
    const slope = Math.tan((camera.fov * pi) / 360),
      // A live case keeps one distance for the whole turn, so it never pumps.
      yaws = turn
        ? Array.from({ length: 24 }, (_, i) => (i * pi) / 12)
        : [pose.yaw],
      e = new T.Euler();
    let dist = 0,
      cx = 0,
      cy = 0;
    const seen = yaws.map((y) => {
      e.set(pose.pitch, y, 0, "XYZ");
      return points.map((p) => p.clone().applyEuler(e));
    });
    if (!turn) {
      // Centre what the eye sees, not the box around it.
      for (let pass = 0; pass < 3; pass++) {
        const d = dist || 600;
        let [l, r, lo, hi] = [9, -9, 9, -9];
        for (const p of seen[0]) {
          const u = (p.x - cx) / (d - p.z),
            v = (p.y - cy) / (d - p.z);
          l = Math.min(l, u);
          r = Math.max(r, u);
          lo = Math.min(lo, v);
          hi = Math.max(hi, v);
        }
        cx += ((l + r) / 2) * d;
        cy += ((lo + hi) / 2) * d;
        dist = 0;
        for (const p of seen[0])
          dist = Math.max(
            dist,
            p.z + Math.abs(p.x - cx) / (slope * camera.aspect),
            p.z + Math.abs(p.y - cy) / slope
          );
      }
    } else
      for (const list of seen)
        for (const p of list)
          dist = Math.max(
            dist,
            p.z + Math.abs(p.x) / (slope * camera.aspect),
            p.z + Math.abs(p.y) / slope
          );
    return { mid, size, bottom: b.min.y - mid.y, dist, cx, cy };
  }

  /**
   * Draws the current pose and returns where: { canvas, x, y, width, height }
   * in real pixels. A shared stage only ever grows its buffer, because
   * resizing it for every widget would cost more than the drawing.
   */
  render(width, height, ratio = 1) {
    if (!this.shell) return null;
    const { renderer } = this,
      canvas = renderer.domElement;
    let w = Math.round(width * ratio),
      h = Math.round(height * ratio);
    if (this.shared) {
      if (
        canvas.width < w ||
        canvas.height < h ||
        renderer.getPixelRatio() !== 1
      ) {
        renderer.setPixelRatio(1);
        renderer.setSize(
          Math.max(canvas.width, w),
          Math.max(canvas.height, h),
          false
        );
      }
      renderer.setViewport(0, 0, w, h);
      renderer.setScissor(0, 0, w, h);
      renderer.setScissorTest(true);
    } else {
      const size = renderer.getSize(new T.Vector2());
      if (
        size.x !== width ||
        size.y !== height ||
        renderer.getPixelRatio() !== ratio
      ) {
        renderer.setPixelRatio(ratio);
        renderer.setSize(width, height, false);
      }
      w = canvas.width;
      h = canvas.height;
    }
    this.#layout();
    this.#frame(width, height);
    renderer.render(this.scene, this.camera);
    return { canvas, x: 0, y: canvas.height - h, width: w, height: h };
  }

  #shot(width, height, pose, ratio) {
    const before = this.pose;
    this.pose = { ...before, ...pose };
    const shot = this.render(width, height, ratio);
    this.pose = before;
    return shot;
  }

  /** One picture on a transparent ground. Returns a canvas. */
  still({ width, height, ratio = 2, ...pose }) {
    const from = this.#shot(width, height, pose, ratio),
      c = document.createElement("canvas");
    c.width = from.width;
    c.height = from.height;
    c.getContext("2d").drawImage(
      from.canvas,
      from.x,
      from.y,
      from.width,
      from.height,
      0,
      0,
      from.width,
      from.height
    );
    return c;
  }

  /** A full turn as one sheet, for pages that must not run WebGL. */
  sprite({ width, height, ratio = 1, frames = 24, columns = 6, ...pose }) {
    const c = document.createElement("canvas"),
      w = Math.round(width * ratio),
      h = Math.round(height * ratio),
      x = c.getContext("2d"),
      fit = this.fit;
    c.width = w * columns;
    c.height = h * Math.ceil(frames / columns);
    this.fit = "turn";
    for (let i = 0; i < frames; i++) {
      const yaw = (pose.yaw ?? this.platform.rest.yaw) - (2 * pi * i) / frames;
      const s = this.#shot(width, height, { ...pose, yaw }, ratio);
      x.drawImage(
        s.canvas,
        s.x,
        s.y,
        s.width,
        s.height,
        (i % columns) * w,
        Math.floor(i / columns) * h,
        w,
        h
      );
    }
    this.fit = fit;
    return c;
  }

  stats() {
    this.renderer.info.autoReset = true;
    const { render, memory } = this.renderer.info;
    return {
      calls: render.calls,
      triangles: render.triangles,
      textures: memory.textures,
    };
  }

  dispose() {
    this.ticket = null;
    for (const set of this.ready.values()) this.#drop(set);
    this.ready.clear();
    for (const shell of this.shells.values())
      shell.root.traverse((o) => {
        if (!o.isMesh) return;
        o.geometry.dispose();
        o.material.dispose();
      });
    this.shells.clear();
    this.scene.environment?.dispose();
    this.renderer.dispose();
    this.renderer.forceContextLoss();
  }
}

function crop([x, y, w, h], [fx, fy, fw, fh]) {
  return [x + fx * w, y + fy * h, fw * w, fh * h];
}
