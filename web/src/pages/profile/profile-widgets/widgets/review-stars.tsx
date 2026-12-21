import { StarFillIcon } from "@primer/octicons-react";
import cn from "classnames";
import "./review-stars.scss";

const STARS = [1, 2, 3, 4, 5];

export function ReviewStars({
  score,
  label,
}: Readonly<{ score: number; label: string }>) {
  return (
    <span className="review-stars" role="img" aria-label={label}>
      {STARS.map((star) => (
        <StarFillIcon
          key={star}
          size={13}
          className={cn("review-stars__star", {
            "review-stars__star--on": star <= score,
          })}
        />
      ))}
    </span>
  );
}
