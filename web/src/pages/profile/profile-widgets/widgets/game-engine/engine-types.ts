export type TileMode = "fill" | "center" | "float";

export interface EngineTile {
  mode: TileMode;
  base: string;
  sizes: Record<string, () => string>;
  summary: () => string;
}

export interface DragTrack {
  a: [number, number];
  b: [number, number];
  h: number;
  w: number;
}

export interface DragBar {
  selector: string;
  track: (element: HTMLElement) => DragTrack | null;
  value: (element: HTMLElement) => number;
  go: (fraction: number, element: HTMLElement) => void;
  set: (element: HTMLElement, fraction: number) => void;
  end?: () => void;
}

export interface HoverRows {
  selector: string;
  ignore: string;
  pointer?: boolean;
  hit: (event: PointerEvent, element: HTMLElement) => number;
  get: () => number;
  set: (index: number) => void;
}

export interface TipPlacement {
  tip: HTMLElement;
  target: HTMLElement;
  x: number;
  y: number;
  isFocus: boolean;
}

export interface GameEngine {
  tiles: Record<string, EngineTile>;
  tips: Map<string, string>;
  drags: DragBar[];
  hovers: HoverRows[];
  fitText: () => void;
  onMount?: () => void;
  decorateTip?: (tip: HTMLElement) => void;
  tipMargin?: (tip: HTMLElement) => number;
  tipLeft?: (target: HTMLElement) => number | null;
  placeTip?: (placement: TipPlacement) => void;
}

export interface EnginePage {
  element: HTMLElement;
  board: HTMLElement;
  signal: AbortSignal;
  query: <T extends Element = HTMLElement>(selector: string) => T | null;
  queryAll: <T extends Element = HTMLElement>(
    selector: string
  ) => NodeListOf<T>;
  listen: (
    type: string,
    listener: (event: never) => void,
    capture?: boolean
  ) => void;
  onResize: (listener: () => void) => void;
}

export interface EngineInput<D> {
  page: EnginePage;
  data: D;
  language: string;
  base: string;
}

export type CreateEngine<D> = (input: EngineInput<D>) => GameEngine;

export interface EngineFont {
  family: string;
  source: string;
  weight?: string;
  style?: string;
  languages?: readonly string[];
}

export interface EngineLook {
  css: string;
  svg?: string;
  fonts?: readonly EngineFont[];
}
