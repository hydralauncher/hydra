import cn from "classnames";
import { genreTone } from "./genres-settings-model";
import type { TopGenre } from "./use-top-genres";

interface GenresRingProps {
  genres: TopGenre[];
  shares: number[];
  isHalf: boolean;
  hovered: number;
  onHover: (index: number) => void;
  label: (genre: TopGenre) => string;
}

export function GenresRing({
  genres,
  shares,
  isHalf,
  hovered,
  onHover,
  label,
}: Readonly<GenresRingProps>) {
  const scale = isHalf ? 0.5 : 1;
  const gap = isHalf ? 1.1 : 1.4;
  let start = 0;

  return (
    <svg viewBox="0 0 100 100" aria-hidden>
      <circle
        className="genres__track"
        cx="50"
        cy="50"
        r="40"
        pathLength={100}
        style={isHalf ? { strokeDasharray: "50 50" } : undefined}
      />
      {genres.map((genre, index) => {
        const value = shares[index] * scale;
        const offset = start;
        start += value;
        return (
          <circle
            key={genre.genre}
            className={cn("genres__segment", {
              "genres__segment--on": hovered === index,
              "genres__segment--dim": hovered > -1 && hovered !== index,
            })}
            cx="50"
            cy="50"
            r="40"
            pathLength={100}
            style={{
              stroke: genreTone(index),
              strokeDasharray: `${Math.max(0.1, value - gap).toFixed(2)} ${(100 - value + gap).toFixed(2)}`,
              strokeDashoffset: (-offset).toFixed(2),
            }}
            onPointerEnter={() => onHover(index)}
            onPointerLeave={() => onHover(-1)}
          >
            <title>{label(genre)}</title>
          </circle>
        );
      })}
    </svg>
  );
}
