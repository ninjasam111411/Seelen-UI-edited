import { useTranslation } from "react-i18next";
import { NavLink } from "react-router";

import { RoutePath } from "../../components/navigation/routes.tsx";
import cs from "./index.module.css";

/** New UI's own start page: what it is and the quickest ways in */
export function Home() {
  const { t } = useTranslation();

  const links = [
    { to: `/widget?${new URLSearchParams({ id: "@seelen/console-room" })}`, label: t("home_page.links.room") },
    { to: `/widget?${new URLSearchParams({ id: "@seelen/fancy-toolbar" })}`, label: t("home_page.links.toolbar") },
    { to: `/widget?${new URLSearchParams({ id: "@seelen/weg" })}`, label: t("home_page.links.dock") },
    { to: RoutePath.Resource, label: t("home_page.links.themes") },
  ];

  return (
    <div className={cs.home}>
      <div className={cs.hero}>
        <img className={cs.logo} src="./logo.svg" />
        <div>
          <h1 className={cs.title}>New UI</h1>
          <p className={cs.subtitle}>{t("home_page.subtitle")}</p>
        </div>
      </div>
      <div className={cs.links}>
        {links.map((link) => (
          <NavLink key={link.to} to={link.to} className={cs.link}>
            {link.label}
          </NavLink>
        ))}
      </div>
    </div>
  );
}
