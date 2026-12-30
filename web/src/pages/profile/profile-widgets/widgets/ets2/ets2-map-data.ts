import { useEffect, useState, type RefObject } from "react";
import { isRecord } from "../slot-game/slot-section";

const RETRIES = 3;
const RETRY_DELAY_MS = 5000;

export interface RoadEdge {
  to: number;
  length: number;
  ferry: boolean;
  points: number[];
}

export interface Ets2Geometry {
  cell: number;
  roads: Record<string, string>[];
  prefabs: Record<string, string>;
  ferries: number[][];
  graph: RoadEdge[][];
}

export function unpack(encoded: string): number[] {
  const bytes = atob(encoded);
  const out: number[] = [];
  let value = 0;
  let shift = 0;
  for (let index = 0; index < bytes.length; index++) {
    const byte = bytes.charCodeAt(index);
    value |= (byte & 127) << shift;
    if (byte & 128) {
      shift += 7;
      continue;
    }
    out.push((value >>> 1) ^ -(value & 1));
    value = 0;
    shift = 0;
  }
  return out;
}

function readGraph(nodes: number, encoded: string): RoadEdge[][] {
  const graph: RoadEdge[][] = Array.from({ length: nodes }, () => []);
  const values = unpack(encoded);
  let index = 0;
  while (index < values.length) {
    const [from, to, length, ferry, count] = values.slice(index, index + 5);
    let x = values[index + 5];
    let y = values[index + 6];
    const points = [x, y];
    for (let point = 1; point < count; point++) {
      x += values[index + 5 + point * 2];
      y += values[index + 6 + point * 2];
      points.push(x, y);
    }
    graph[from]?.push({ to, length, ferry: ferry === 1, points });
    const back: number[] = [];
    for (let point = count - 1; point >= 0; point--) {
      back.push(points[point * 2], points[point * 2 + 1]);
    }
    graph[to]?.push({ to: from, length, ferry: ferry === 1, points: back });
    index += 5 + count * 2;
  }
  return graph;
}

const pending = new Map<string, Promise<Ets2Geometry | null>>();
const loaded = new Map<string, Ets2Geometry>();

const fetchJson = async (url: string): Promise<unknown> => {
  const response = await fetch(url);
  return response.ok ? response.json() : null;
};

async function fetchGeometry(
  mapUrl: string,
  graphUrl: string
): Promise<Ets2Geometry | null> {
  const [map, graph] = await Promise.all([
    fetchJson(mapUrl),
    fetchJson(graphUrl),
  ]);
  if (!isRecord(map) || !Array.isArray(map.roads)) return null;
  if (!isRecord(map.prefabs) || !Array.isArray(map.ferries)) return null;
  if (!isRecord(graph) || typeof graph.edges !== "string") return null;
  return {
    cell: Number(map.cell) || 2048,
    roads: map.roads as Record<string, string>[],
    prefabs: map.prefabs as Record<string, string>,
    ferries: map.ferries as number[][],
    graph: readGraph(Number(graph.nodes) || 0, graph.edges),
  };
}

function loadGeometry(mapUrl: string, graphUrl: string) {
  const cached = pending.get(mapUrl);
  if (cached) return cached;
  const promise = fetchGeometry(mapUrl, graphUrl)
    .catch(() => null)
    .then((geometry) => {
      if (geometry) loaded.set(mapUrl, geometry);
      else pending.delete(mapUrl);
      return geometry;
    });
  pending.set(mapUrl, promise);
  return promise;
}

export function useEts2Geometry(
  mapUrl: string | undefined,
  graphUrl: string | undefined,
  target: RefObject<HTMLElement | null>
) {
  const [state, setState] = useState<{
    url: string;
    geometry: Ets2Geometry;
  } | null>(null);

  useEffect(() => {
    const element = target.current;
    if (!mapUrl || !graphUrl || !element) return;
    let cancelled = false;
    let timer: number | undefined;
    const attempt = (tries: number) => {
      loadGeometry(mapUrl, graphUrl)
        .then((geometry) => {
          if (cancelled) return;
          if (geometry) {
            setState({ url: mapUrl, geometry });
            return;
          }
          if (tries >= RETRIES) return;
          timer = window.setTimeout(
            () => attempt(tries + 1),
            RETRY_DELAY_MS * (tries + 1)
          );
        })
        .catch(() => undefined);
    };
    const observer = new IntersectionObserver((entries) => {
      if (!entries.some((entry) => entry.isIntersecting)) return;
      observer.disconnect();
      attempt(0);
    });
    observer.observe(element);
    return () => {
      cancelled = true;
      observer.disconnect();
      window.clearTimeout(timer);
    };
  }, [mapUrl, graphUrl, target]);

  if (!mapUrl) return null;
  if (state?.url === mapUrl) return state.geometry;
  return loaded.get(mapUrl) ?? null;
}
