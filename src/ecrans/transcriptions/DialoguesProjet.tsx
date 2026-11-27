import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { ChampTexte, Dialogue } from "@/ui";

/** Rename: one field, Enter confirms. */
export const DialogueRenommer = ({
  ouvert,
  titre,
  surRenommer,
  onFermer,
  libelle,
  action,
}: {
  ouvert: boolean;
  titre: string;
  libelle?: string;
  /** Label of the confirm button. */
  action?: string;
  surRenommer: (titre: string) => void;
  onFermer: () => void;
}) => {
  const { t } = useTranslation("transcriptions");
  const [valeur, setValeur] = useState(titre);
  useEffect(() => {
    if (ouvert) setValeur(titre);
  }, [ouvert, titre]);
  const valide = valeur.trim() !== "";
  const confirmer = () => valide && surRenommer(valeur.trim());
  return (
    <Dialogue
      ouvert={ouvert}
      titre={libelle ?? t("renommer.titre")}
      annuler={t("annuler")}
      onFermer={onFermer}
      confirmer={{
        libelle: action ?? t("renommer.action"),
        action: confirmer,
        desactive: !valide,
      }}
    >
      <ChampTexte
        value={valeur}
        aria-label={t("renommer.champ")}
        className="w-full"
        onChange={(e) => setValeur(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") confirmer();
        }}
      />
    </Dialogue>
  );
};

/** New tags, comma separated (Mac: DialogueEtiquette). */
export const DialogueEtiquette = ({
  ouvert,
  surAjouter,
  onFermer,
}: {
  ouvert: boolean;
  surAjouter: (tags: string[]) => void;
  onFermer: () => void;
}) => {
  const { t } = useTranslation("transcriptions");
  const [valeur, setValeur] = useState("");
  useEffect(() => {
    if (ouvert) setValeur("");
  }, [ouvert]);
  const tags = valeur
    .split(",")
    .map((x) => x.trim())
    .filter(Boolean);
  return (
    <Dialogue
      ouvert={ouvert}
      titre={t("etiquettes.nouvelle")}
      texte={t("etiquettes.aide")}
      annuler={t("annuler")}
      onFermer={onFermer}
      confirmer={{
        libelle: t("etiquettes.ajouter"),
        action: () => surAjouter(tags),
        desactive: tags.length === 0,
      }}
    >
      <ChampTexte
        value={valeur}
        placeholder={t("etiquettes.exemple")}
        aria-label={t("etiquettes.nouvelle")}
        className="w-full"
        onChange={(e) => setValeur(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && tags.length > 0) surAjouter(tags);
        }}
      />
    </Dialogue>
  );
};
