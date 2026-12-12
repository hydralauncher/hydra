import Skeleton from "react-loading-skeleton";
import "./achievements-content.scss";

const SKELETON_ROW_COUNT = 6;

/** The page's shape while the game and its achievements load. */
export function AchievementsSkeleton() {
  return (
    <div className="achievements-content">
      <Skeleton
        containerClassName="achievements-content__skeleton-hero"
        height="100%"
        borderRadius={12}
      />

      <div className="achievements-content__skeleton-toolbar">
        <Skeleton height={40} width={360} borderRadius={8} />
        <Skeleton height={40} width={180} borderRadius={8} />
      </div>

      <div className="achievements-content__skeleton-list">
        {Array.from({ length: SKELETON_ROW_COUNT }, (_, index) => (
          <Skeleton key={index} height={90} borderRadius={8} />
        ))}
      </div>
    </div>
  );
}
