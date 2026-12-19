import { useTranslation } from "react-i18next";

import cs from "./index.module.css";

/** Where New UI comes from */
export function Credits() {
  const { t } = useTranslation();
  return (
    <div className={cs.credits}>
      <h1 className={cs.title}>{t("credits.title")}</h1>
      <div className={cs.card}>
        <h2>Seelen UI</h2>
        <p>{t("credits.seelen")}</p>
        <a href="https://github.com/eythaann/Seelen-UI" target="_blank">github.com/eythaann/Seelen-UI</a>
        <p className={cs.license}>{t("credits.license")}</p>
        <a href="https://github.com/ninjasam111411/Seelen-UI-edited" target="_blank">{t("credits.source")}</a>
      </div>
      <div className={cs.card}>
        <h2>Poly Haven</h2>
        <p>{t("credits.polyhaven")}</p>
        <a href="https://polyhaven.com" target="_blank">polyhaven.com</a>
      </div>
    </div>
  );
}
