import type { Ets2Geometry, RoadEdge } from "./ets2-map-data";

export interface RoutePoint {
  node: number | null;
  x: number;
  y: number;
}

export interface RoutePaths {
  road: Path2D;
  ferry: Path2D;
}

class Queue {
  private readonly items: [distance: number, node: number][] = [];

  push(distance: number, node: number) {
    const items = this.items;
    let index = items.push([distance, node]) - 1;
    while (index > 0) {
      const parent = (index - 1) >> 1;
      if (items[parent][0] <= distance) break;
      items[index] = items[parent];
      index = parent;
    }
    items[index] = [distance, node];
  }

  pop() {
    const items = this.items;
    const top = items[0];
    const last = items.pop();
    if (!top || !last || items.length === 0) return top;
    let index = 0;
    for (;;) {
      let child = index * 2 + 1;
      if (child >= items.length) break;
      if (child + 1 < items.length && items[child + 1][0] < items[child][0]) {
        child += 1;
      }
      if (items[child][0] >= last[0]) break;
      items[index] = items[child];
      index = child;
    }
    items[index] = last;
    return top;
  }
}

type Step = [from: number, edge: RoadEdge];

function shortestTree(
  graph: RoadEdge[][],
  source: number,
  targets: ReadonlySet<number>
) {
  const distance = new Map<number, number>([[source, 0]]);
  const previous = new Map<number, Step>();
  const left = new Set(targets);
  const queue = new Queue();
  queue.push(0, source);
  for (;;) {
    const next = queue.pop();
    if (!next || left.size === 0) break;
    const [reached, node] = next;
    if (reached > (distance.get(node) ?? Infinity)) continue;
    left.delete(node);
    for (const edge of graph[node] ?? []) {
      const total = reached + edge.length;
      if (total >= (distance.get(edge.to) ?? Infinity)) continue;
      distance.set(edge.to, total);
      previous.set(edge.to, [node, edge]);
      queue.push(total, edge.to);
    }
  }
  return previous;
}

function draw(path: Path2D, points: number[]) {
  path.moveTo(points[0], points[1]);
  for (let index = 2; index < points.length; index += 2) {
    path.lineTo(points[index], points[index + 1]);
  }
}

export function routePaths(
  geometry: Ets2Geometry,
  pairs: readonly [RoutePoint, RoutePoint][]
): RoutePaths {
  const road = new Path2D();
  const ferry = new Path2D();
  const drawn = new Set<RoadEdge>();
  const sources = new Map<number, [RoutePoint, RoutePoint][]>();
  const straight = ([from, to]: [RoutePoint, RoutePoint]) =>
    draw(ferry, [from.x, from.y, to.x, to.y]);

  for (const pair of pairs) {
    const [from, to] = pair;
    if (from.node === null || to.node === null) {
      straight(pair);
      continue;
    }
    const list = sources.get(from.node);
    if (list) list.push(pair);
    else sources.set(from.node, [pair]);
  }

  for (const [source, list] of sources) {
    const targets = new Set(list.map(([, to]) => to.node as number));
    const previous = shortestTree(geometry.graph, source, targets);
    for (const pair of list) {
      let node = pair[1].node as number;
      if (node !== source && !previous.has(node)) {
        straight(pair);
        continue;
      }
      while (node !== source) {
        const step = previous.get(node);
        if (!step) break;
        const [from, edge] = step;
        if (!drawn.has(edge)) {
          drawn.add(edge);
          draw(edge.ferry ? ferry : road, edge.points);
        }
        node = from;
      }
    }
  }
  return { road, ferry };
}
