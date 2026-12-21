export interface CaseLogo {
  canvas: HTMLCanvasElement;
  width: number;
  height: number;
  light: number;
}

export function readLogo(image: HTMLImageElement): CaseLogo | null;

export function fitLogo(
  logo: CaseLogo | null,
  width: number,
  height: number
): { width: number; height: number } | null;
