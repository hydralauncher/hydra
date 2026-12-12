import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { MilestoneIcon } from "@primer/octicons-react";

import { useDocumentTitle } from "@renderer/hooks/use-document-title";

import "./not-found.scss";

export default function NotFound() {
  const { t } = useTranslation("app");
  useDocumentTitle(t("not_found_title"));

  return (
    <section className="not-found">
      <MilestoneIcon size={48} className="not-found__icon" />
      <h1 className="not-found__title">{t("not_found_title")}</h1>
      <p className="not-found__description">{t("not_found_description")}</p>
      <Link to="/" className="button button--outline not-found__home-link">
        {t("not_found_go_home")}
      </Link>
    </section>
  );
}
