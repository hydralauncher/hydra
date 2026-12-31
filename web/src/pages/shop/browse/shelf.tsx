import {
  useCallback,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { useTranslation } from "react-i18next";
import { ChevronLeftIcon, ChevronRightIcon } from "@primer/octicons-react";
import { Button } from "@renderer/components";
import type { ShopItem } from "../catalogue/shop-model";
import { ShopCard } from "../item/shop-card";
import "./shelf.scss";

const PAGE_SHARE = 0.8;
const EDGE_PX = 4;

interface ShelfProps {
  icon?: ReactNode;
  title: ReactNode;
  subtitle?: ReactNode;
  notice?: ReactNode;
  items: readonly ShopItem[];
  seeAllLabel?: string;
  onSeeAll?: () => void;
}

export function Shelf({
  icon,
  title,
  subtitle,
  notice,
  items,
  seeAllLabel,
  onSeeAll,
}: Readonly<ShelfProps>) {
  const { t } = useTranslation("shop");
  const railRef = useRef<HTMLDivElement>(null);
  const [edges, setEdges] = useState({ start: true, end: true });

  const markEdges = useCallback(() => {
    const rail = railRef.current;
    if (!rail) return;
    const start = rail.scrollLeft <= EDGE_PX;
    const end =
      rail.scrollLeft + rail.clientWidth >= rail.scrollWidth - EDGE_PX;
    setEdges((current) =>
      current.start === start && current.end === end ? current : { start, end }
    );
  }, []);

  useLayoutEffect(() => {
    const rail = railRef.current;
    if (!rail) return undefined;
    const observer = new ResizeObserver(markEdges);
    observer.observe(rail);
    return () => observer.disconnect();
  }, [markEdges]);

  useLayoutEffect(markEdges, [items, markEdges]);

  const scroll = (direction: 1 | -1) => {
    const rail = railRef.current;
    rail?.scrollBy({
      left: direction * rail.clientWidth * PAGE_SHARE,
      behavior: "smooth",
    });
  };

  return (
    <section className="shop-shelf">
      <header className="shop-shelf__header">
        {icon}
        <div className="shop-shelf__heading">
          <h2>{title}</h2>
          {subtitle && <p>{subtitle}</p>}
        </div>
        {onSeeAll && (
          <Button
            theme="outline"
            className="shop-shelf__all"
            onClick={onSeeAll}
          >
            {seeAllLabel}
          </Button>
        )}
      </header>
      {notice}
      <div
        className="shop-shelf__frame"
        data-start={edges.start}
        data-end={edges.end}
      >
        <div ref={railRef} className="shop-shelf__rail" onScroll={markEdges}>
          {items.map((item) => (
            <ShopCard key={item.id} item={item} />
          ))}
        </div>
        {!edges.start && (
          <button
            type="button"
            className="shop-shelf__arrow shop-shelf__arrow--start"
            title={t("previous")}
            aria-label={t("previous")}
            onClick={() => scroll(-1)}
          >
            <ChevronLeftIcon size={16} />
          </button>
        )}
        {!edges.end && (
          <button
            type="button"
            className="shop-shelf__arrow shop-shelf__arrow--end"
            title={t("next")}
            aria-label={t("next")}
            onClick={() => scroll(1)}
          >
            <ChevronRightIcon size={16} />
          </button>
        )}
      </div>
    </section>
  );
}
