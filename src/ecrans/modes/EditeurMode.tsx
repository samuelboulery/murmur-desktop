import { Minus, Plus } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import {
  commands,
  type AppRef,
  type Mode,
  type ModeProcessing,
} from "@/bindings";
import {
  Bouton,
  Groupe,
  Icone,
  Interrupteur,
  Rangee,
  Selecteur,
  ZoneTexte,
  ChampTexte,
  cx,
} from "@/ui";
import { appeler } from "./appel";
import { EnregistreurRaccourci } from "./EnregistreurRaccourci";
import { IconeMode } from "./IconeMode";
import {
  appsProposees,
  BUDGET_SECONDES,
  CLES_ICONES,
  egaux,
  ICONES,
  MAX_INSTRUCTIONS,
  teinteDe,
  TEINTES,
  TRAITEMENTS,
} from "./logique";

/**
 * A row with a control on the right that is not a single field: not a
 * `<label>`, which would click its first button. Laid out as `Rangee`: the
 * help text wraps, and when it would get narrower than `libelle` the
 * control moves under it, where its icons and buttons wrap in turn.
 */
const LigneControle = ({
  libelle,
  aide,
  children,
}: {
  libelle: string;
  aide?: string;
  children: ReactNode;
}) => (
  <div className="flex flex-wrap items-center justify-between gap-x-moyen gap-y-petit px-large py-moyen">
    <span
      className={cx(
        "flex min-w-0 flex-1 flex-col gap-fin",
        aide && "basis-libelle",
      )}
    >
      <span className="text-corps text-encre-corps">{libelle}</span>
      {aide && <span className="text-corps text-encre-second">{aide}</span>}
    </span>
    <span className="ml-auto flex min-w-0 flex-wrap items-center justify-end gap-petit">
      {children}
    </span>
  </div>
);

/**
 * Editor of one mode (Mac: EditeurMode in VueModes.swift): name, look,
 * shortcut, processing, context, apps. Edits a draft; Save sends the whole
 * mode to Rust, whose refusal is shown as it is worded.
 */
export const EditeurMode = ({
  mode,
  actif,
  langue,
  surEnregistre,
  surActiver,
}: {
  mode: Mode;
  /** This mode is the one dictation takes when no app claims one. */
  actif: boolean;
  /** Language dictation answers in, named, or null when not known. */
  langue: string | null;
  /** The mode was saved: the list reads again. */
  surEnregistre: () => void;
  surActiver: () => void;
}) => {
  const { t } = useTranslation("modes");
  const [brouillon, setBrouillon] = useState(mode);
  const [faute, setFaute] = useState<string | null>(null);
  const [enCours, setEnCours] = useState(false);
  const [ouvertes, setOuvertes] = useState<AppRef[]>([]);
  const [choix, setChoix] = useState<"ferme" | "charge" | "ouvert">("ferme");
  const [erreurApps, setErreurApps] = useState<string | null>(null);

  // What Rust holds changed (a save here, an event): follow it unless the
  // draft has edits of its own.
  const connu = useRef(mode);
  useEffect(() => {
    setBrouillon((b) => (egaux(b, connu.current) ? mode : b));
    connu.current = mode;
  }, [mode]);

  const modifie = !egaux(brouillon, mode);
  const modifier = (patch: Partial<Mode>) => {
    setFaute(null);
    setBrouillon((b) => ({ ...b, ...patch }));
  };

  const enregistrer = async () => {
    setEnCours(true);
    const r = await appeler(commands.updateMode(brouillon));
    setEnCours(false);
    if (r.ok) {
      setFaute(null);
      connu.current = r.data;
      setBrouillon(r.data);
      surEnregistre();
    } else setFaute(r.message);
  };

  const ouvrirApps = async () => {
    if (choix !== "ferme") return setChoix("ferme");
    setChoix("charge");
    setErreurApps(null);
    const r = await appeler(commands.listRunningApps());
    if (r.ok) setOuvertes(r.data);
    else setErreurApps(r.message);
    setChoix("ouvert");
  };

  // The names of the apps already tied, as far as the running list knows them.
  useEffect(() => {
    let vivant = true;
    void commands.listRunningApps().then((r) => {
      if (vivant && r.status === "ok") setOuvertes(r.data);
    });
    return () => {
      vivant = false;
    };
  }, []);
  const nomApp = (id: string) => ouvertes.find((a) => a.id === id)?.name ?? id;

  const apps = brouillon.apps ?? [];
  const traitement = brouillon.processing ?? "raw";
  const brut = traitement === "raw";
  const proposees = appsProposees(ouvertes, apps);

  return (
    <div className="flex min-w-0 flex-col gap-bloc">
      <Groupe titre={t("editeur.mode")}>
        <Rangee libelle={t("editeur.nom")}>
          <ChampTexte
            className="w-[220px]"
            value={brouillon.name}
            onChange={(e) => modifier({ name: e.target.value })}
          />
        </Rangee>
        <LigneControle libelle={t("editeur.icone")}>
          <div
            role="radiogroup"
            aria-label={t("editeur.icone")}
            className="flex flex-wrap justify-end gap-fin"
          >
            {CLES_ICONES.map((cle) => {
              const choisie = (brouillon.icon ?? "mic") === cle;
              return (
                <button
                  key={cle}
                  type="button"
                  role="radio"
                  aria-checked={choisie}
                  aria-label={t(`symboles.${cle}`)}
                  title={t(`symboles.${cle}`)}
                  onClick={() => modifier({ icon: cle })}
                  className={cx(
                    "focus-contour mouvement-doux grid size-controle cursor-pointer place-items-center rounded-controle border transition-colors",
                    choisie
                      ? "border-arete-survol bg-surface-selection text-encre-titre"
                      : "border-transparent text-encre-second hover:bg-surface-survol hover:text-encre-titre",
                  )}
                >
                  <Icone symbole={ICONES[cle]} cote={16} />
                </button>
              );
            })}
          </div>
        </LigneControle>
        <Rangee libelle={t("editeur.teinte")}>
          <IconeMode
            icone={brouillon.icon ?? "mic"}
            teinte={brouillon.tint ?? "blue"}
            cote={20}
          />
          <Selecteur
            largeur={170}
            options={TEINTES.map((valeur) => ({
              valeur,
              libelle: t(`teintes.${valeur}`),
            }))}
            valeur={teinteDe(brouillon.tint ?? "blue")}
            onChange={(tint) => modifier({ tint })}
          />
        </Rangee>
        <LigneControle
          libelle={t("editeur.raccourci")}
          aide={t("editeur.raccourciAide")}
        >
          <EnregistreurRaccourci
            nom={t("editeur.raccourci")}
            valeur={brouillon.shortcut ?? null}
            onChange={(shortcut) => modifier({ shortcut })}
            onErreur={setFaute}
          />
        </LigneControle>
      </Groupe>

      <Groupe
        titre={t("editeur.traitementGroupe")}
        note={t("editeur.traitementNote", { secondes: BUDGET_SECONDES })}
      >
        <Rangee
          libelle={t("editeur.traitement")}
          aide={t(`traitements.${traitement}.aide`)}
        >
          <Selecteur
            options={TRAITEMENTS.map((valeur) => ({
              valeur,
              libelle: t(`traitements.${valeur}.libelle`),
            }))}
            valeur={traitement}
            onChange={(processing: ModeProcessing) => modifier({ processing })}
          />
        </Rangee>
        {traitement === "custom" && (
          <div className="flex flex-col gap-petit px-large py-moyen">
            <ZoneTexte
              aria-label={t("editeur.instructions")}
              placeholder={t("editeur.instructionsExemple")}
              rows={4}
              value={brouillon.instructions ?? ""}
              onChange={(e) => modifier({ instructions: e.target.value })}
              invalide={
                (brouillon.instructions ?? "").length > MAX_INSTRUCTIONS
              }
            />
            <p className="text-second text-encre-second">
              {t("editeur.compteur", {
                count: (brouillon.instructions ?? "").length,
                max: MAX_INSTRUCTIONS,
              })}
            </p>
          </div>
        )}
        <Rangee
          libelle={t("editeur.contexte")}
          aide={t("editeur.contexteAide")}
          desactive={brut}
        >
          <Interrupteur
            actif={brouillon.context ?? false}
            disabled={brut}
            onChange={(context) => modifier({ context })}
          />
        </Rangee>
      </Groupe>

      <Groupe titre={t("editeur.apps")} note={t("editeur.appsNote")}>
        {apps.map((id) => (
          <Rangee key={id} libelle={nomApp(id)}>
            <Bouton
              variante="icone"
              aria-label={t("editeur.retirer", { app: nomApp(id) })}
              onClick={() => modifier({ apps: apps.filter((a) => a !== id) })}
              icone={<Minus size={14} aria-hidden="true" />}
            />
          </Rangee>
        ))}
        <div className="flex flex-col gap-petit px-large py-moyen">
          <div>
            <Bouton
              aria-expanded={choix !== "ferme"}
              onClick={() => void ouvrirApps()}
              icone={<Plus size={14} aria-hidden="true" />}
            >
              {t("editeur.ajouterApp")}
            </Bouton>
          </div>
          {choix === "ouvert" &&
            (erreurApps ? (
              <p role="alert" className="text-second text-encre-titre">
                {erreurApps}
              </p>
            ) : proposees.length === 0 ? (
              <p className="text-second text-encre-second">
                {t("editeur.aucuneApp")}
              </p>
            ) : (
              <ul
                aria-label={t("editeur.appsOuvertes")}
                className="flex max-h-[180px] flex-col overflow-y-auto rounded-controle border border-arete-controle bg-surface-repos p-serre"
              >
                {proposees.map((a) => (
                  <li key={a.id}>
                    <button
                      type="button"
                      onClick={() => {
                        modifier({ apps: [...apps, a.id] });
                        setChoix("ferme");
                      }}
                      className="focus-contour flex h-controle w-full cursor-pointer items-center justify-between gap-petit rounded-controle px-petit text-left text-corps text-encre-corps hover:bg-surface-survol hover:text-encre-titre"
                    >
                      <span className="truncate">{a.name}</span>
                      <span className="shrink-0 text-second text-encre-faible">
                        {a.id}
                      </span>
                    </button>
                  </li>
                ))}
              </ul>
            ))}
        </div>
      </Groupe>

      <div className="flex items-center gap-moyen">
        <p
          role={faute ? "alert" : undefined}
          className={cx(
            "line-clamp-2 min-w-0 flex-1 text-second",
            faute
              ? "flex items-center gap-petit text-encre-titre"
              : "text-encre-second",
          )}
        >
          {faute ? (
            <>
              <Icone symbole="exclamationmark.triangle" cote={14} />
              {faute}
            </>
          ) : modifie ? (
            t("pied.nonEnregistre")
          ) : (
            langue && t("pied.langue", { langue })
          )}
        </p>
        <Bouton
          disabled={!modifie || enCours}
          onClick={() => void enregistrer()}
        >
          {t("pied.enregistrer")}
        </Bouton>
        <Bouton disabled={actif} onClick={surActiver}>
          {actif ? t("pied.actif") : t("pied.activer")}
        </Bouton>
      </div>
    </div>
  );
};
