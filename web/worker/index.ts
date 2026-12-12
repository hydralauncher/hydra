import { buildGamePath, buildProfilePath } from "../shared/app-paths";

interface Env {
  ASSETS: Fetcher;
  API_URL: string;
}

interface PreviewImage {
  url: string;
  width: number;
  height: number;
  alt: string;
}

interface GamePreview {
  title: string;
  description: string;
  image: PreviewImage | null;
}

interface UserPreview {
  title: string;
  description: string;
  image: PreviewImage | null;
  public: boolean;
}

type PreviewRoute =
  | { kind: "game"; shop: string; objectId: string; achievements: boolean }
  | { kind: "profile"; userId: string };

interface Tags {
  title: string;
  description: string;
  canonical: string;
  type: "website" | "profile";
  ogTitle: string;
  image: PreviewImage;
  robots: [name: string, content: string][];
}

const SITE_NAME = "Hydra";
const THEME_COLOR = "#121212";
const API_TIMEOUT_MS = 1500;
const API_CACHE_TTL_SECONDS = 300;

const DEFAULT_IMAGE = {
  path: "/og-default.jpg",
  width: 1200,
  height: 630,
  alt: "Hydra Launcher",
};

const decodeSegment = (segment: string) => {
  try {
    return decodeURIComponent(segment);
  } catch {
    return segment;
  }
};

const matchRoute = (pathname: string): PreviewRoute | null => {
  const parts = pathname.split("/").filter(Boolean).map(decodeSegment);

  if (parts[0] === "game" && parts.length >= 3) {
    return {
      kind: "game",
      shop: parts[1],
      objectId: parts[2],
      achievements: parts.at(-1) === "achievements",
    };
  }

  if (parts[0] === "profile" && parts.length >= 2) {
    return { kind: "profile", userId: parts[1] };
  }

  return null;
};

const fetchPreview = async <T>(
  env: Env,
  path: string
): Promise<T | "not-found" | null> => {
  try {
    const response = await fetch(`${env.API_URL}${path}`, {
      signal: AbortSignal.timeout(API_TIMEOUT_MS),
      cf: { cacheTtl: API_CACHE_TTL_SECONDS, cacheEverything: true },
    });
    if (response.status === 404) return "not-found";
    if (!response.ok) return null;
    return (await response.json()) as T;
  } catch {
    return null;
  }
};

const escapeAttribute = (value: string) =>
  value
    .replace(/&/g, "&amp;")
    .replace(/"/g, "&quot;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;");

const renderTags = (tags: Tags) => {
  const meta = (key: "name" | "property", name: string, content: string) =>
    `<meta ${key}="${name}" content="${escapeAttribute(content)}">`;

  return [
    `<title>${escapeAttribute(tags.title)}</title>`,
    meta("name", "description", tags.description),
    `<link rel="canonical" href="${escapeAttribute(tags.canonical)}">`,
    meta("property", "og:type", tags.type),
    meta("property", "og:site_name", SITE_NAME),
    meta("property", "og:title", tags.ogTitle),
    meta("property", "og:description", tags.description),
    meta("property", "og:url", tags.canonical),
    meta("property", "og:image", tags.image.url),
    meta("property", "og:image:width", String(tags.image.width)),
    meta("property", "og:image:height", String(tags.image.height)),
    meta("property", "og:image:type", "image/jpeg"),
    meta("property", "og:image:alt", tags.image.alt),
    meta("name", "twitter:card", "summary_large_image"),
    meta("name", "twitter:title", tags.ogTitle),
    meta("name", "twitter:description", tags.description),
    meta("name", "twitter:image", tags.image.url),
    meta("name", "theme-color", THEME_COLOR),
    ...tags.robots.map(([name, content]) => meta("name", name, content)),
  ].join("");
};

const defaultImage = (origin: string): PreviewImage => ({
  url: `${origin}${DEFAULT_IMAGE.path}`,
  width: DEFAULT_IMAGE.width,
  height: DEFAULT_IMAGE.height,
  alt: DEFAULT_IMAGE.alt,
});

const gameTags = async (
  env: Env,
  origin: string,
  route: Extract<PreviewRoute, { kind: "game" }>
): Promise<Tags | "not-found" | null> => {
  const preview = await fetchPreview<GamePreview>(
    env,
    `/previews/games/${encodeURIComponent(route.shop)}/${encodeURIComponent(route.objectId)}`
  );
  if (!preview || preview === "not-found") return preview;

  const gamePath = buildGamePath({
    shop: route.shop,
    objectId: route.objectId,
    title: preview.title,
  });

  return {
    title: route.achievements
      ? `${preview.title} achievements · ${SITE_NAME}`
      : `${preview.title} · ${SITE_NAME}`,
    description: preview.description,
    canonical: `${origin}${route.achievements ? `${gamePath}/achievements` : gamePath}`,
    type: "website",
    ogTitle: preview.title,
    image: preview.image ?? defaultImage(origin),
    robots: [],
  };
};

const profileTags = async (
  env: Env,
  origin: string,
  route: Extract<PreviewRoute, { kind: "profile" }>
): Promise<Tags | "not-found" | null> => {
  const preview = await fetchPreview<UserPreview>(
    env,
    `/previews/users/${encodeURIComponent(route.userId)}`
  );
  if (!preview || preview === "not-found") return preview;

  return {
    title: `${preview.title} · ${SITE_NAME}`,
    description: preview.description,
    canonical: `${origin}${buildProfilePath(route.userId)}`,
    type: "profile",
    ogTitle: preview.title,
    image: preview.image ?? defaultImage(origin),
    // A bare robots noindex also stops Telegram's preview; search engines are named instead.
    robots: preview.public
      ? [
          ["googlebot", "noindex"],
          ["bingbot", "noindex"],
        ]
      : [["robots", "noindex"]],
  };
};

const PRESET_TAG_SELECTORS = [
  "title",
  'meta[name="description"]',
  'meta[name="theme-color"]',
  'meta[property^="og:"]',
  'meta[name^="twitter:"]',
  'link[rel="canonical"]',
];

export default {
  async fetch(request, env): Promise<Response> {
    const shell = await env.ASSETS.fetch(request);
    const url = new URL(request.url);
    const route = matchRoute(url.pathname);

    if (
      !route ||
      request.method !== "GET" ||
      !shell.headers.get("content-type")?.includes("text/html")
    ) {
      return shell;
    }

    const tags =
      route.kind === "game"
        ? await gameTags(env, url.origin, route)
        : await profileTags(env, url.origin, route);

    if (tags === null) return shell;

    if (tags === "not-found") {
      const notFound = new Response(shell.body, {
        status: 404,
        headers: shell.headers,
      });
      notFound.headers.set("X-Robots-Tag", "noindex");
      return notFound;
    }

    let rewriter = new HTMLRewriter();
    for (const selector of PRESET_TAG_SELECTORS) {
      rewriter = rewriter.on(selector, {
        element: (element) => {
          element.remove();
        },
      });
    }

    return rewriter
      .on("head", {
        element: (element) => {
          element.prepend(renderTags(tags), { html: true });
        },
      })
      .transform(shell);
  },
} satisfies ExportedHandler<Env>;
