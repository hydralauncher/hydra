import type { Game, SteamShortcut } from "@types";

/** shortcuts.vdf can hold the appid signed; Steam's folders use unsigned. */
export const toUnsigned = (appId: number) => appId >>> 0;

const parseRunLink = (launchOptions: string | undefined) => {
  const match = /hydralauncher:\/\/run\?[^"\s]+/.exec(launchOptions ?? "");
  if (!match) return null;
  try {
    return new URL(match[0]).searchParams;
  } catch {
    return null;
  }
};

export const isHydraSteamShortcut = (shortcut: SteamShortcut, game: Game) => {
  const params = parseRunLink(shortcut.LaunchOptions);
  return (
    params?.get("shop") === game.shop &&
    params.get("objectId") === game.objectId
  );
};

/** Finds the `"<appid>" { ... }` block inside CompatToolMapping. */
export const findCompatToolBlock = (content: string, appId: number) => {
  const section = /"CompatToolMapping"\s*\{/i.exec(content);
  if (!section) return null;

  const bodyStart = section.index + section[0].length;
  let depth = 1;
  let bodyEnd = bodyStart;
  while (bodyEnd < content.length && depth > 0) {
    if (content[bodyEnd] === "{") depth++;
    else if (content[bodyEnd] === "}") depth--;
    bodyEnd++;
  }

  // Mapping entries are flat key/value blocks.
  const entry = /"(\d+)"\s*\{([^{}]*)\}/g;
  entry.lastIndex = bodyStart;
  for (let match = entry.exec(content); match; match = entry.exec(content)) {
    if (match.index >= bodyEnd) break;
    if (match[1] !== String(toUnsigned(appId))) continue;
    const end = match.index + match[0].length;
    const lineStart = content.lastIndexOf("\n", match.index) + 1;
    return {
      name: /"name"\s*"([^"]*)"/i.exec(match[2])?.[1] ?? "",
      start: lineStart,
      end: content[end] === "\n" ? end + 1 : end,
    };
  }
  return null;
};
