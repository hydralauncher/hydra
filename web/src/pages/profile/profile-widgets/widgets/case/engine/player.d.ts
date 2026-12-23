export interface CasePose {
  yaw: number;
  pitch: number;
}

export interface CaseArt {
  front: string;
  back: string;
  spine: string | null;
  media: string | null;
  logo: string | null;
}

export interface CaseGame {
  title: string;
  platform: string;
  region: string;
  wear: 0 | 1 | 2;
  art: CaseArt;
}

export interface CaseViewOptions {
  width?: number;
  height?: number;
  rest?: CasePose;
  turntable?: boolean;
  hover?: boolean;
  drag?: boolean;
  onPaint?: () => void;
  onSwap?: () => void;
}

export interface CasePointerEvent {
  currentTarget: Element;
  pointerType: string;
  pointerId: number;
  clientX: number;
  clientY: number;
}

export interface CaseHandlers {
  enter: (event: CasePointerEvent) => void;
  leave: () => void;
  focus: (event: { currentTarget: Element }) => void;
  blur: () => void;
  down: (event: CasePointerEvent) => void;
  move: (event: CasePointerEvent) => void;
  up: (event: CasePointerEvent) => void;
  click: () => void;
  key: (event: { key: string; preventDefault: () => void }) => void;
}

export const ANGLES: Record<"front" | "quarter" | "spine" | "back", CasePose>;

export class CasePlayer {
  constructor(options: {
    stock: (name: string) => string | null;
    ratio?: number;
  });
  view(id: string, options: CaseViewOptions): unknown;
  attach(id: string, canvas: HTMLCanvasElement | null): void;
  show(
    id: string,
    game: CaseGame,
    options?: { whirl?: boolean }
  ): Promise<void>;
  present(id: string): void;
  peek(id: string): void;
  nudge(id: string): void;
  toggle(id: string): void;
  handlers(id: string, tap?: () => void): CaseHandlers;
  remove(id: string): void;
  rest(): void;
}
