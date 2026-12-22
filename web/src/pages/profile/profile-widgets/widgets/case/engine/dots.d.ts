type Rgba = readonly [r: number, g: number, b: number, alpha: number];

export interface DotLook {
  rest: Rgba;
  lit: Rgba;
}

export class DotField {
  constructor(
    canvas: HTMLCanvasElement,
    options: { width: number; height: number; gap?: number; ratio?: number }
  );
  set(
    look: DotLook | null,
    options?: { x?: number; y?: number; instant?: boolean }
  ): void;
  shock(x?: number, y?: number, power?: number): void;
  resize(width: number, height: number): void;
  point(x: number, y: number): void;
  leave(): void;
}
