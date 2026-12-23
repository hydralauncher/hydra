import { useTranslation } from "react-i18next";
import { AlertIcon } from "@primer/octicons-react";
import { Button } from "@renderer/components";
import { TabEmpty } from "./tab-empty";
import "./tab-failure.scss";

interface TabFailureProps {
  title: string;
  isLine?: boolean;
  onRetry: () => void;
}

export function TabFailure({
  title,
  isLine = false,
  onRetry,
}: Readonly<TabFailureProps>) {
  const { t } = useTranslation("user_profile");
  const retry = (
    <Button data-track="profile_tab_retry" theme="outline" onClick={onRetry}>
      {t("profile_layout_retry")}
    </Button>
  );

  if (isLine) {
    return (
      <div className="showcase-failure-line" role="alert">
        <span>{title}</span>
        {retry}
      </div>
    );
  }

  return (
    <div role="alert">
      <TabEmpty icon={AlertIcon} title={title}>
        {retry}
      </TabEmpty>
    </div>
  );
}
