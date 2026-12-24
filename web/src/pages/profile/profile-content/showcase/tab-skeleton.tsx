import { useTranslation } from "react-i18next";
import cn from "classnames";
import "./showcase.scss";
import "./tab-skeleton.scss";

interface TabSkeletonProps {
  count: number;
  className?: string;
  shapeClassName?: string;
}

export function TabSkeleton({
  count,
  className,
  shapeClassName,
}: Readonly<TabSkeletonProps>) {
  const { t } = useTranslation("user_profile");

  return (
    <div className={className} role="status" aria-label={t("loading")}>
      {Array.from({ length: count }, (_, index) => (
        <div
          key={index}
          className={cn("showcase-skeleton__shape", shapeClassName)}
        />
      ))}
    </div>
  );
}
