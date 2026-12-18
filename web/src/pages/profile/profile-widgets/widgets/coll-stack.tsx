import cn from "classnames";

interface CollStackProps {
  covers: string[];
  className?: string;
}

export function CollStack({ covers, className }: Readonly<CollStackProps>) {
  return (
    <span className={cn("coll-stack", className)} aria-hidden>
      {covers.map((cover, index) => (
        <img
          key={cover}
          className={`coll-stack__cover coll-stack__cover--${index}`}
          src={cover}
          alt=""
          loading="lazy"
        />
      ))}
    </span>
  );
}
