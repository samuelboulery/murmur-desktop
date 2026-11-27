import { useTranslation } from "react-i18next";
import { Page } from "@/ui";
import { ModeleTexte } from "./ModeleTexte";
import { Transcription } from "./Transcription";
import { Voix } from "./Voix";

/** The Mac's Models screen: what hears, what formats, and who speaks. */
export const EcranModeles = () => {
  const { t: tc } = useTranslation("commun");
  return (
    <Page
      titre={tc("rubriques.modeles.titre")}
      sousTitre={tc("rubriques.modeles.sousTitre")}
    >
      <Transcription />
      <ModeleTexte />
      <Voix />
    </Page>
  );
};
