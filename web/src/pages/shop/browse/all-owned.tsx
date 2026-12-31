import { useTranslation } from "react-i18next";
import { SearchIcon } from "@primer/octicons-react";
import { Button } from "@renderer/components";
import { TabEmpty } from "@renderer/pages/profile/profile-content/showcase/tab-empty";

export function AllOwned({
  onShowOwned,
}: Readonly<{ onShowOwned: () => void }>) {
  const { t } = useTranslation("shop");
  return (
    <TabEmpty icon={SearchIcon} title={t("all_owned")}>
      <Button theme="outline" onClick={onShowOwned}>
        {t("show_owned")}
      </Button>
    </TabEmpty>
  );
}
