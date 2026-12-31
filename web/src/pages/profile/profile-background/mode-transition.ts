const DURATION_MS = 520;
const EASING = "cubic-bezier(0.3, 0, 0.1, 1)";
const BANNER_RADIUS = "12px";
const NO_RADIUS = "0px";
const TIMING: KeyframeAnimationOptions = {
  duration: DURATION_MS,
  easing: EASING,
  fill: "both",
};

const HERO = ".profile-showcase-hero";
const BANNER = ".profile-showcase-hero__banner";
const PAGE = ".profile-page-background";
const PAGE_VIEW = ".profile-page-background__view";
const PAGE_IMAGE = ".profile-page-background__image";
const HEAD = ".profile-showcase-hero__head";
const PHOTO = ".profile-showcase-hero__photo";
const TOOLS = ".profile-edit__banner-tools";
const BODY = ".profile-body";

interface ImagePlacement {
  src: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

interface Art {
  element: HTMLElement;
  region: DOMRect;
  radius: string;
  placement: ImagePlacement | null;
}

interface Snapshot {
  art: (Omit<Art, "element"> & { ghost: HTMLElement }) | null;
  photo: DOMRect | null;
  tools: DOMRect | null;
  body: DOMRect | null;
}

let pending: Snapshot | null = null;
let running: Animation[] = [];
let ghost: HTMLElement | null = null;
let restorePicture: (() => void) | null = null;

const find = (selector: string, root: ParentNode = document) =>
  root.querySelector<HTMLElement>(selector);

const rectOf = (selector: string) =>
  find(selector)?.getBoundingClientRect() ?? null;

const getPlacement = (root: HTMLElement): ImagePlacement | null => {
  const image = root.querySelector("img");
  if (!image?.naturalWidth || !image.naturalHeight) return null;
  const rect = image.getBoundingClientRect();
  const scale = Math.max(
    rect.width / image.naturalWidth,
    rect.height / image.naturalHeight
  );
  const width = image.naturalWidth * scale;
  const height = image.naturalHeight * scale;
  const [alignX, alignY] = getComputedStyle(image)
    .objectPosition.split(" ")
    .map((value) => Number.parseFloat(value) / 100);
  return {
    src: image.currentSrc || image.src,
    x: rect.x + (rect.width - width) * alignX,
    y: rect.y + (rect.height - height) * alignY,
    width,
    height,
  };
};

const readArt = (): Art | null => {
  const page = find(`${PAGE}:not([data-ghost])`);
  const element = page ?? find(BANNER);
  if (!element) return null;
  const isBoxed = !page && Boolean(find(`${HERO}--banner`));
  return {
    element,
    region: (page ? find(PAGE_VIEW, page)! : element).getBoundingClientRect(),
    radius: isBoxed ? BANNER_RADIUS : NO_RADIUS,
    placement: getPlacement(element),
  };
};

const makeGhost = ({ element }: Art) => {
  const copy = element.cloneNode(true) as HTMLElement;
  if (element.matches(PAGE)) {
    copy.style.zIndex = "0";
    copy.dataset.ghost = "";
    return copy;
  }
  const hero = element.closest<HTMLElement>(HERO)!;
  const host = hero.parentElement!.getBoundingClientRect();
  const rect = hero.getBoundingClientRect();
  const shell = hero.cloneNode(false) as HTMLElement;
  Object.assign(shell.style, {
    position: "absolute",
    left: `${rect.x - host.x}px`,
    top: `${rect.y - host.y}px`,
    width: `${rect.width}px`,
    height: `${rect.height}px`,
    maxWidth: "none",
    margin: "0",
    zIndex: "0",
    pointerEvents: "none",
  });
  shell.dataset.ghost = "";
  shell.append(copy);
  return shell;
};

const stop = () => {
  running.forEach((animation) => animation.cancel());
  running = [];
  ghost?.remove();
  ghost = null;
  restorePicture?.();
  restorePicture = null;
};

const play = (
  element: Element | null,
  frames: Keyframe[] | PropertyIndexedKeyframes,
  options = TIMING
) => {
  if (element) running.push(element.animate(frames, options));
};

const fadeIn = (element: HTMLElement | null) => {
  const frames = { opacity: [0, 1] };
  play(element, frames);
  play(element?.closest(`${HERO}--fade`) ?? null, frames, {
    ...TIMING,
    pseudoElement: "::after",
  });
};

const slide = (element: Element | null, x: number, y: number) => {
  if (x || y) play(element, { translate: [`${x}px ${y}px`, "0px 0px"] });
};

const clipTo = (box: DOMRect, region: DOMRect, radius: string) =>
  `inset(${region.top - box.top}px ${box.right - region.right}px ${
    box.bottom - region.bottom
  }px ${region.left - box.left}px round ${radius})`;

const showWholePicture = (element: HTMLElement, own: ImagePlacement) => {
  const holder = find(PAGE_IMAGE, element) ?? element;
  const picture = find(":scope > img, :scope > .adjusted-image", holder);
  if (!picture) return null;

  const stage = document.createElement("div");
  stage.className = "adjusted-image";
  Object.assign(stage.style, { position: "absolute", inset: "0" });
  const image = new Image();
  image.src = own.src;
  image.alt = "";
  stage.append(image);
  picture.after(stage);
  picture.style.visibility = "hidden";

  const box = stage.getBoundingClientRect();
  Object.assign(image.style, {
    position: "absolute",
    left: `${own.x - box.x}px`,
    top: `${own.y - box.y}px`,
    width: `${own.width}px`,
    height: `${own.height}px`,
    maxWidth: "none",
    transformOrigin: "0 0",
  });
  return {
    image,
    restore: () => {
      stage.remove();
      picture.style.visibility = "";
    },
  };
};

const matchPlacement = (own: ImagePlacement, other: ImagePlacement) =>
  `translate(${other.x - own.x}px, ${other.y - own.y}px) scale(${
    other.width / own.width
  }, ${other.height / own.height})`;

const areaOf = ({ width, height }: DOMRect) => width * height;

const morphArt = (before: Snapshot["art"], after: Art | null) => {
  const wrapper = find(".profile__wrapper");
  if (!wrapper) return;

  if (before) {
    ghost = before.ghost;
    wrapper.prepend(ghost);
  }
  const old = ghost && (ghost.matches(PAGE) ? ghost : find(BANNER, ghost));

  if (!before || !after || !old) {
    fadeIn(after?.element ?? null);
    play(ghost, { opacity: [1, 0] });
    return;
  }

  if (before.placement && after.placement) {
    const next = showWholePicture(after.element, after.placement);
    const previous = showWholePicture(old, before.placement);
    restorePicture = next?.restore ?? null;
    play(next?.image ?? null, {
      transform: [matchPlacement(after.placement, before.placement), "none"],
    });
    play(previous?.image ?? null, {
      transform: ["none", matchPlacement(before.placement, after.placement)],
    });
  }

  const isGrowing = areaOf(after.region) >= areaOf(before.region);
  const clipped = isGrowing ? after.element : old;
  const box = clipped.getBoundingClientRect();
  play(clipped, {
    clipPath: [
      clipTo(box, before.region, before.radius),
      clipTo(box, after.region, after.radius),
    ],
  });
  const isBehind = after.element.matches(PAGE);
  if (!isBehind) fadeIn(after.element);
  play(ghost, { opacity: isBehind ? [1, 0] : [1, 1, 0] });
};

export const captureMode = () => {
  const art = readArt();
  pending = {
    art: art && {
      ghost: makeGhost(art),
      region: art.region,
      radius: art.radius,
      placement: art.placement,
    },
    photo: rectOf(PHOTO),
    tools: rectOf(TOOLS),
    body: rectOf(BODY),
  };
  requestAnimationFrame(() => {
    pending = null;
  });
};

export const playModeChange = () => {
  const before = pending;
  pending = null;
  if (!before) return;
  stop();

  const photo = rectOf(PHOTO);
  const tools = rectOf(TOOLS);
  const body = rectOf(BODY);
  const after = readArt();

  if (before.photo && photo) {
    const x = before.photo.x - photo.x;
    const y = before.photo.y - photo.y;
    slide(find(HEAD), x, y);
    if (before.tools && tools) {
      slide(
        find(TOOLS),
        before.tools.x - tools.x - x,
        before.tools.y - tools.y - y
      );
    }
  }
  if (before.body && body) slide(find(BODY), 0, before.body.y - body.y);
  morphArt(before.art, after);

  const current = running;
  void Promise.allSettled(current.map(({ finished }) => finished)).then(() => {
    if (running === current) stop();
  });
};
