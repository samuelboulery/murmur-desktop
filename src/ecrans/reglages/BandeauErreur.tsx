import { useTranslation } from "react-i18next";
import { Bandeau } from "@/ui";
import { libelleErreur } from "./erreur";

/** The last failure of a settings read or write, shown where it happened. */
export const Erreur = ({ erreur }: { erreur: unknown }) => {
  const { t } = useTranslation("reglages");
  if (!erreur) return null;
  return <Bandeau message={libelleErreur(t, erreur)} />;
};
