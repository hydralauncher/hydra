import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { WidgetType } from "../../layout/layout-document";
import { safeAssetBase } from "../slot-game/asset-base";
import { pickSizeKey } from "../slot-game/size-key";
import { StatsGate, type StatsData } from "../slot-game/stats-gate";
import type { ReadSlot } from "../slot-game/use-slot-section";
import { WidgetEmpty } from "../widget-empty";
import type { WidgetProps } from "../widget-props";
import type { CreateEngine, EngineLook } from "./engine-types";
import { useGameFiles, type GameFiles } from "./game-files";
import { mountEngine } from "./mount-engine";
import "./engine-widget.scss";

export interface EngineModule<D> {
  createEngine: CreateEngine<D>;
  look: EngineLook;
}

export interface EngineGame<D> {
  prefix: string;
  load: () => Promise<EngineModule<D>>;
  files: (tile: string, language: string, data: StatsData["data"]) => string[];
  read: (data: StatsData["data"], files: GameFiles, tile: string) => D;
  pickLanguage: (locale: string) => string;
  localeOf: (language: string) => string;
  readSlot?: ReadSlot;
}

interface EngineTileSpec {
  type: WidgetType;
  tile: string;
  sizes: readonly string[];
}

interface EngineCardProps<D> {
  game: EngineGame<D>;
  spec: EngineTileSpec;
  section: StatsData;
  size: WidgetProps["size"];
  isEditing: boolean;
}

function useEngineModule<D>(load: EngineGame<D>["load"]) {
  const [engine, setEngine] = useState<EngineModule<D> | null>(null);
  const [hasFailed, setHasFailed] = useState(false);
  useEffect(() => {
    let cancelled = false;
    load()
      .then((loaded) => {
        if (!cancelled) setEngine(loaded);
      })
      .catch(() => {
        if (!cancelled) setHasFailed(true);
      });
    return () => {
      cancelled = true;
    };
  }, [load]);
  return { engine, hasFailed };
}

function EngineCard<D>({
  game,
  spec: { type, tile, sizes },
  section,
  size,
  isEditing,
}: Readonly<EngineCardProps<D>>) {
  const { t, i18n } = useTranslation("user_profile");
  const hostRef = useRef<HTMLDivElement>(null);
  const [hasCrashed, setHasCrashed] = useState(false);
  const { engine, hasFailed } = useEngineModule(game.load);
  const { data, assetsBaseUrl } = section;
  const language = game.pickLanguage(i18n.language);
  const label = t(`widget_${type}_name`);
  const base = safeAssetBase(assetsBaseUrl);
  const files = useGameFiles(base, game.files(tile, language, data));
  const loaded = files.status === "ready" ? files.files : null;
  const sizeKey = pickSizeKey(type, size, sizes, (key): key is string =>
    sizes.includes(key)
  );
  const { content, isUnreadable } = useMemo(() => {
    if (!loaded) return { content: null, isUnreadable: false };
    try {
      return { content: game.read(data, loaded, tile), isUnreadable: false };
    } catch {
      return { content: null, isUnreadable: true };
    }
  }, [game, data, loaded, tile]);
  const hasProblem =
    isUnreadable || hasCrashed || hasFailed || files.status === "failed";

  useEffect(() => {
    const host = hostRef.current;
    if (!host || !engine || !content) return;
    try {
      const stop = mountEngine({
        ...engine,
        host,
        base,
        data: content,
        tile,
        size: sizeKey,
        label,
        language,
        locale: game.localeOf(language),
      });
      return stop;
    } catch {
      setHasCrashed(true);
      return undefined;
    }
  }, [game, engine, content, base, tile, sizeKey, label, language]);

  if (hasProblem) {
    return (
      <WidgetEmpty label={label} text={t(`${game.prefix}_empty_not_loaded`)} />
    );
  }
  return <div ref={hostRef} className="engine-widget" inert={isEditing} />;
}

export function createEngineWidget<D>(
  game: EngineGame<D>,
  spec: EngineTileSpec
) {
  return function EngineWidget(props: Readonly<WidgetProps>) {
    return (
      <StatsGate
        type={spec.type}
        prefix={game.prefix}
        widget={props}
        readSlot={game.readSlot}
      >
        {(section) => (
          <EngineCard
            game={game}
            spec={spec}
            section={section}
            size={props.size}
            isEditing={props.isEditing}
          />
        )}
      </StatsGate>
    );
  };
}
