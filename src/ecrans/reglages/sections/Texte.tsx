import { useEffect, useRef, useState, type ChangeEvent } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { useTranslation } from "react-i18next";
import { Download } from "lucide-react";
import { commands } from "@/bindings";
import { useSettings } from "@/hooks/useSettings";
import { useOsType } from "@/hooks/useOsType";
import { Bouton, ChampTexte, Groupe, Icone, Rangee, ZoneTexte } from "@/ui";
import { ChampNombre, usePlage } from "../controles";
import { libelleErreur } from "../erreur";
import {
  MAX_REMPLACEMENTS,
  MAX_VOCABULAIRE,
  PONCTUATION_FR,
  fusionner,
  termesVocabulaire,
  type Remplacement,
} from "../dictionnaire";

type Bilan = { message: string; erreur: boolean };

const Resultat = ({ bilan }: { bilan: Bilan | null }) =>
  bilan && (
    <p
      role={bilan.erreur ? "alert" : "status"}
      className="flex items-center gap-demi text-second text-encre-second"
    >
      <Icone
        symbole={bilan.erreur ? "exclamationmark.triangle" : "list.bullet"}
        cote={13}
      />
      {bilan.message}
    </p>
  );

const lireFichier = (fichier: File) => fichier.text();

const Collage = () => {
  const { t } = useTranslation("reglages");
  const os = useOsType();
  const { settings, updateSetting } = useSettings();
  const plage = usePlage();
  if (!settings) return null;
  const touche = os === "macos" ? "⌘V" : "Ctrl+V";
  return (
    <Groupe titre={t("texte.collage.titre")} note={t("texte.collage.note")}>
      <Rangee
        libelle={t("texte.collage.avant", { touche })}
        aide={plage(0, 500, "ms")}
      >
        <ChampNombre
          nom={t("texte.collage.avant", { touche })}
          valeur={settings.paste_delay_ms ?? 60}
          bornes={[0, 500]}
          unite="ms"
          onChange={(v) => void updateSetting("paste_delay_ms", v)}
        />
      </Rangee>
      <Rangee libelle={t("texte.collage.apres")} aide={plage(100, 10000, "ms")}>
        <ChampNombre
          nom={t("texte.collage.apres")}
          valeur={settings.paste_delay_after_ms ?? 600}
          bornes={[100, 10000]}
          unite="ms"
          onChange={(v) => void updateSetting("paste_delay_after_ms", v)}
        />
      </Rangee>
    </Groupe>
  );
};

const Vocabulaire = () => {
  const { t } = useTranslation("reglages");
  const { settings, updateSetting } = useSettings();
  const [texte, setTexte] = useState("");
  const [bilan, setBilan] = useState<Bilan | null>(null);
  const fichier = useRef<HTMLInputElement>(null);
  const termes = settings?.custom_words ?? [];

  // The text follows the settings unless the person is mid-edit on the same list.
  useEffect(() => {
    setTexte((courant) =>
      termesVocabulaire(courant).join("\n") === termes.join("\n")
        ? courant
        : termes.join("\n"),
    );
  }, [termes.join("\n")]);

  const enregistrer = (liste: string[]) => {
    if (liste.length > MAX_VOCABULAIRE) {
      setBilan({
        message: t("texte.vocabulaire.trop", {
          n: liste.length,
          max: MAX_VOCABULAIRE,
        }),
        erreur: true,
      });
      return;
    }
    setBilan(null);
    void updateSetting("custom_words", liste);
  };

  const importer = async (e: ChangeEvent<HTMLInputElement>) => {
    const choisi = e.target.files?.[0];
    e.target.value = "";
    if (!choisi) return;
    try {
      const lus = termesVocabulaire(await lireFichier(choisi));
      if (!lus.length) {
        setBilan({
          message: t("texte.vocabulaire.aucunTerme", { nom: choisi.name }),
          erreur: true,
        });
        return;
      }
      const fusion = termesVocabulaire([...termes, ...lus].join("\n"));
      if (fusion.length > MAX_VOCABULAIRE) {
        setBilan({
          message: t("texte.vocabulaire.trop", {
            n: fusion.length,
            max: MAX_VOCABULAIRE,
          }),
          erreur: true,
        });
        return;
      }
      const ajoutes = fusion.length - termes.length;
      setTexte(fusion.join("\n"));
      void updateSetting("custom_words", fusion);
      setBilan({
        message: t("texte.vocabulaire.importe", {
          count: ajoutes,
          ecartes: lus.length - ajoutes,
        }),
        erreur: false,
      });
    } catch (err) {
      console.error("vocabulary import failed:", err);
      setBilan({
        message: t("texte.vocabulaire.illisible", { nom: choisi.name }),
        erreur: true,
      });
    }
  };

  return (
    <Groupe
      titre={t("texte.vocabulaire.titre")}
      note={t("texte.vocabulaire.note", {
        n: termes.length,
        max: MAX_VOCABULAIRE,
      })}
    >
      <Rangee libelle={t("texte.vocabulaire.libelle")} libre>
        <ZoneTexte
          rows={5}
          value={texte}
          placeholder={t("texte.vocabulaire.exemple")}
          aria-label={t("texte.vocabulaire.libelle")}
          onChange={(e) => setTexte(e.target.value)}
          onBlur={() => enregistrer(termesVocabulaire(texte))}
        />
      </Rangee>
      <div className="flex flex-col gap-petit px-large py-moyen">
        <div>
          <Bouton
            icone={<Download size={14} aria-hidden="true" />}
            onClick={() => fichier.current?.click()}
          >
            {t("texte.vocabulaire.importer")}
          </Bouton>
          <input
            ref={fichier}
            type="file"
            accept=".csv,.txt,text/csv,text/plain"
            hidden
            aria-hidden="true"
            tabIndex={-1}
            onChange={(e) => void importer(e)}
          />
        </div>
        <Resultat bilan={bilan} />
      </div>
    </Groupe>
  );
};

const Remplacements = () => {
  const { t } = useTranslation("reglages");
  const { settings, updateSetting, refreshSettings } = useSettings();
  const [lignes, setLignes] = useState<Remplacement[]>([]);
  const [bilan, setBilan] = useState<Bilan | null>(null);
  const reglees = settings?.text_replacements ?? [];
  const cle = JSON.stringify(reglees);

  useEffect(() => {
    setLignes((courantes) =>
      JSON.stringify(courantes.filter((r) => r.from.trim())) === cle
        ? courantes
        : reglees.map((r) => ({ from: r.from, to: r.to })),
    );
  }, [cle]);

  const enregistrer = (suite: Remplacement[]) => {
    setLignes(suite);
    void updateSetting(
      "text_replacements",
      suite.filter((r) => r.from.trim()),
    );
  };

  const ajouter = (nouvelles: Remplacement[]) => {
    const { regles, ecartees } = fusionner(lignes, nouvelles);
    if (regles.length > MAX_REMPLACEMENTS) {
      setBilan({
        message: t("texte.remplacements.trop", {
          n: regles.length,
          max: MAX_REMPLACEMENTS,
        }),
        erreur: true,
      });
      return;
    }
    enregistrer(regles);
    setBilan({
      message: t("texte.remplacements.ajoutees", {
        count: nouvelles.length - ecartees,
        ecartees,
      }),
      erreur: false,
    });
  };

  // The system pickers, and the file itself is read and written by the
  // backend (`import_replacements`, `export_replacements`).
  const importer = async () => {
    try {
      const choisi = await open({
        multiple: false,
        directory: false,
        filters: [{ name: "JSON, CSV", extensions: ["json", "csv", "txt"] }],
      });
      if (typeof choisi !== "string") return;
      const nom = choisi.split(/[\\/]/).pop() ?? choisi;
      const r = await commands.importReplacements(choisi);
      if (r.status === "error") {
        console.error("replacements import refused:", r.error);
        setBilan({
          message: t("texte.remplacements.import.echec", {
            nom,
            detail: libelleErreur(t, r.error),
          }),
          erreur: true,
        });
        return;
      }
      await refreshSettings();
      setBilan({
        message: t("texte.remplacements.importees", {
          count: r.data.added,
          ignorees: r.data.ignored,
        }),
        erreur: false,
      });
    } catch (e) {
      console.error("replacements import failed:", e);
      setBilan({
        message: t("texte.remplacements.import.echec", {
          nom: "",
          detail: String(e),
        }),
        erreur: true,
      });
    }
  };

  const exporter = async () => {
    try {
      const chemin = await save({
        defaultPath: "klythi-dictionnaire.json",
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (!chemin) return;
      const r = await commands.exportReplacements(chemin);
      if (r.status === "error") {
        console.error("replacements export refused:", r.error);
        setBilan({
          message: t("texte.remplacements.export.echec", {
            detail: libelleErreur(t, r.error),
          }),
          erreur: true,
        });
        return;
      }
      setBilan({
        message: t("texte.remplacements.exportees", { count: r.data }),
        erreur: false,
      });
    } catch (e) {
      console.error("replacements export failed:", e);
      setBilan({
        message: t("texte.remplacements.export.echec", { detail: String(e) }),
        erreur: true,
      });
    }
  };

  const modifier = (i: number, champ: keyof Remplacement, valeur: string) =>
    setLignes((l) =>
      l.map((r, j) => (j === i ? { ...r, [champ]: valeur } : r)),
    );

  return (
    <Groupe
      titre={t("texte.remplacements.titre")}
      note={t("texte.remplacements.note", { max: MAX_REMPLACEMENTS })}
    >
      {lignes.length === 0 && (
        <p className="px-large py-moyen text-second text-encre-second">
          {t("texte.remplacements.aucun")}
        </p>
      )}
      {lignes.map((r, i) => (
        <div key={i} className="flex items-center gap-petit px-large py-moyen">
          <ChampTexte
            className="min-w-0 flex-1"
            placeholder={t("texte.remplacements.dicte")}
            aria-label={t("texte.remplacements.dicteRegle", { n: i + 1 })}
            value={r.from}
            onChange={(e) => modifier(i, "from", e.target.value)}
            onBlur={() => enregistrer(lignes)}
          />
          <span aria-hidden="true" className="text-encre-second">
            →
          </span>
          <ChampTexte
            className="min-w-0 flex-1"
            placeholder={t("texte.remplacements.remplace")}
            aria-label={t("texte.remplacements.remplaceRegle", { n: i + 1 })}
            value={r.to}
            onChange={(e) => modifier(i, "to", e.target.value)}
            onBlur={() => enregistrer(lignes)}
          />
          <Bouton
            variante="icone"
            aria-label={t("texte.remplacements.supprimer", { n: i + 1 })}
            onClick={() => enregistrer(lignes.filter((_, j) => j !== i))}
            icone={<span aria-hidden="true">−</span>}
          />
        </div>
      ))}
      <div className="flex flex-col gap-petit px-large py-moyen">
        <div className="flex flex-wrap items-center gap-petit">
          <Bouton
            disabled={lignes.length >= MAX_REMPLACEMENTS}
            onClick={() => setLignes((l) => [...l, { from: "", to: "" }])}
          >
            {t("texte.remplacements.ajouter")}
          </Bouton>
          <span className="flex-1" />
          <Bouton
            title={t("texte.remplacements.ponctuationAide")}
            onClick={() => ajouter(PONCTUATION_FR)}
          >
            {t("texte.remplacements.ponctuation")}
          </Bouton>
          <Bouton onClick={() => void importer()}>
            {t("texte.remplacements.importer")}
          </Bouton>
          <Bouton
            disabled={lignes.length === 0}
            onClick={() => void exporter()}
          >
            {t("texte.remplacements.exporter")}
          </Bouton>
        </div>
        <Resultat bilan={bilan} />
      </div>
    </Groupe>
  );
};

/** The Mac's "Texte" section: pasting, vocabulary, replacements. */
export const Texte = () => (
  <>
    <Collage />
    <Vocabulaire />
    <Remplacements />
  </>
);
