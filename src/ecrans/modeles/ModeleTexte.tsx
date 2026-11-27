import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { open } from "@tauri-apps/plugin-dialog";
import {
  commands,
  events,
  type LocalTextModel,
  type TextModelSource,
  type TextModelStatus,
  type TextModelTest,
  type TextServerState,
} from "@/bindings";
import { useSettings } from "@/hooks/useSettings";
import { useMurmur } from "@/ecrans/reglages/useMurmur";
import { libelleErreur } from "@/ecrans/reglages/erreur";
import {
  Bandeau,
  BarreDouce,
  Bouton,
  ChampTexte,
  Groupe,
  Icone,
  Rangee,
  Roue,
  Selecteur,
} from "@/ui";
import { adresseLocale, formatOctets } from "./format";
import { Ligne } from "./Ligne";
import { useTelechargements } from "./telechargements";

const SOURCES: TextModelSource[] = ["local", "ollama", "remote"];
const AUCUN = "";

/** Runs a command that returns a `Result`, and says what failed. */
const useAppel = () => {
  const { t } = useTranslation("modeles");
  const [erreur, setErreur] = useState<string | null>(null);
  const appeler = useCallback(
    async <T,>(
      nom: string,
      commande: () => Promise<
        { status: "ok"; data: T } | { status: "error"; error: unknown }
      >,
    ): Promise<T | undefined> => {
      try {
        const r = await commande();
        if (r.status === "ok") {
          setErreur(null);
          return r.data;
        }
        console.error(`${nom} failed:`, r.error);
        setErreur(libelleErreur(t, r.error));
      } catch (e) {
        console.error(`${nom} threw:`, e);
        setErreur(libelleErreur(t, String(e)));
      }
      return undefined;
    },
    [t],
  );
  return { erreur, setErreur, appeler };
};

const EtatServeur = ({ serveur }: { serveur: TextServerState }) => {
  const { t } = useTranslation("modeles");
  switch (serveur.state) {
    case "stopped":
      return <span>{t("texte.serveur.arrete")}</span>;
    case "starting":
      return (
        <span className="inline-flex items-center gap-petit">
          <Roue libelle={t("texte.serveur.demarrage")} />
          {t("texte.serveur.demarrage")}
        </span>
      );
    case "running":
      return <span>{t("texte.serveur.enMarche")}</span>;
    case "failed":
      return (
        <span>{t("texte.serveur.echec", { message: serveur.message })}</span>
      );
  }
};

/** Local source: the bundled llama-server and a GGUF from the catalog. */
const Local = ({
  modeles,
  choisi,
  statut,
  recharger,
  onChoisir,
}: {
  modeles: LocalTextModel[];
  choisi: string;
  statut: TextModelStatus | null;
  recharger: () => void;
  onChoisir: (id: string) => void;
}) => {
  const { t, i18n } = useTranslation("modeles");
  const { erreur, appeler } = useAppel();
  const { etats, demarre, oublie } = useTelechargements("text", recharger);
  const [serveur, setServeur] = useState<TextServerState | null>(null);

  useEffect(() => {
    const ecoute = events.textServerState.listen((e) => setServeur(e.payload));
    ecoute.catch((err) =>
      console.error("text-server-state listener failed:", err),
    );
    return () => {
      void ecoute.then((off) => off()).catch(() => undefined);
    };
  }, []);
  const etatServeur = serveur ??
    statut?.server ?? { state: "stopped" as const };
  const modele = modeles.find((m) => m.id === choisi);
  const telechargement = modele ? etats[modele.id] : undefined;
  const enCours =
    modele?.downloading ||
    telechargement?.state === "downloading" ||
    telechargement?.state === "verifying";

  const choisirFichier = async () => {
    try {
      const chemin = await open({
        multiple: false,
        directory: false,
        filters: [{ name: "GGUF", extensions: ["gguf"] }],
      });
      if (typeof chemin === "string") onChoisir(chemin);
    } catch (e) {
      console.error("gguf picker failed:", e);
    }
  };

  return (
    <>
      <Rangee libelle={t("texte.local.modele")}>
        <Selecteur
          largeur={280}
          valeur={choisi}
          onChange={onChoisir}
          options={[
            { valeur: AUCUN, libelle: t("texte.local.aucun") },
            ...modeles.map((m) => ({
              valeur: m.id,
              libelle: `${m.label} · ${formatOctets(m.size_bytes, i18n.language)}`,
            })),
            ...(choisi && !modeles.some((m) => m.id === choisi)
              ? [
                  {
                    valeur: choisi,
                    libelle: choisi.split(/[\\/]/).pop() ?? choisi,
                  },
                ]
              : []),
          ]}
        />
      </Rangee>
      {modele && (
        <Ligne
          nom={t("texte.local.fichier")}
          detail={
            modele.installed
              ? t("texte.local.telecharge", {
                  taille: formatOctets(modele.size_bytes, i18n.language),
                })
              : undefined
          }
          bas={
            enCours && (
              <BarreDouce
                libelle={t("texte.local.telechargement", { nom: modele.label })}
                valeur={
                  telechargement?.state === "downloading" &&
                  telechargement.total_bytes > 0
                    ? telechargement.downloaded_bytes /
                      telechargement.total_bytes
                    : undefined
                }
              />
            )
          }
        >
          {enCours ? (
            <Bouton
              onClick={async () => {
                await appeler("cancel_text_model_download", () =>
                  commands.cancelTextModelDownload(modele.id),
                );
                oublie(modele.id);
                recharger();
              }}
            >
              {t("texte.local.annuler")}
            </Bouton>
          ) : modele.installed ? (
            <Bouton
              onClick={async () => {
                await appeler("delete_text_model", () =>
                  commands.deleteTextModel(modele.id),
                );
                recharger();
              }}
            >
              {t("texte.local.supprimer")}
            </Bouton>
          ) : (
            <Bouton
              onClick={async () => {
                demarre(modele.id);
                const r = await appeler("download_text_model", () =>
                  commands.downloadTextModel(modele.id),
                );
                if (r === undefined) oublie(modele.id);
              }}
            >
              {t("texte.local.telecharger", {
                taille: formatOctets(modele.size_bytes, i18n.language),
              })}
            </Bouton>
          )}
        </Ligne>
      )}
      {telechargement?.state === "failed" && (
        <div className="px-large py-moyen">
          <Bandeau
            message={t("texte.local.echec", {
              message: telechargement.message,
            })}
          />
        </div>
      )}
      <Rangee libelle={t("texte.local.autre")}>
        <Bouton onClick={() => void choisirFichier()}>
          {t("texte.local.choisir")}
        </Bouton>
      </Rangee>
      <Ligne nom={t("texte.serveur.titre")} detail={undefined}>
        <span className="text-corps text-encre-second">
          <EtatServeur serveur={etatServeur} />
        </span>
        {etatServeur.state === "running" || etatServeur.state === "starting" ? (
          <Bouton
            onClick={() =>
              void appeler("stop_text_server", () => commands.stopTextServer())
            }
          >
            {t("texte.serveur.arreter")}
          </Bouton>
        ) : (
          <Bouton
            onClick={() =>
              void appeler("start_text_server", () =>
                commands.startTextServer(),
              )
            }
          >
            {t("texte.serveur.demarrer")}
          </Bouton>
        )}
      </Ligne>
      {erreur && (
        <div className="px-large py-moyen">
          <Bandeau message={erreur} />
        </div>
      )}
    </>
  );
};

/** Ollama source: the server's address and one of its installed models. */
const Ollama = ({
  adresse,
  modele,
  onAdresse,
  onModele,
}: {
  adresse: string;
  modele: string;
  onAdresse: (adresse: string) => void;
  onModele: (modele: string) => void;
}) => {
  const { t } = useTranslation("modeles");
  const { erreur, appeler } = useAppel();
  const [modeles, setModeles] = useState<string[]>([]);
  const [charge, setCharge] = useState(false);
  const [saisie, setSaisie] = useState(adresse);
  useEffect(() => setSaisie(adresse), [adresse]);

  const rafraichir = useCallback(
    async (url: string) => {
      setCharge(true);
      const liste = await appeler("list_ollama_models", () =>
        commands.listOllamaModels(url),
      );
      setCharge(false);
      if (!liste) {
        setModeles([]);
        return;
      }
      setModeles(liste);
      if (!modele && liste[0]) onModele(liste[0]);
    },
    [appeler, modele, onModele],
  );
  useEffect(() => {
    void rafraichir(adresse);
    // Once per address.
  }, [adresse]);

  return (
    <>
      <Rangee libelle={t("texte.ollama.adresse")}>
        <ChampTexte
          className="w-[220px]"
          aria-label={t("texte.ollama.adresse")}
          placeholder="http://127.0.0.1:11434"
          value={saisie}
          onChange={(e) => setSaisie(e.target.value)}
          onBlur={() =>
            saisie.trim() &&
            saisie.trim() !== adresse &&
            onAdresse(saisie.trim())
          }
          onKeyDown={(e) => {
            if (e.key === "Enter") e.currentTarget.blur();
          }}
        />
      </Rangee>
      <Rangee libelle={t("texte.ollama.modele")}>
        <Selecteur
          largeur={200}
          aria-label={t("texte.ollama.modele")}
          valeur={modele}
          onChange={onModele}
          options={[
            ...(modeles.includes(modele)
              ? []
              : [
                  { valeur: modele, libelle: modele || t("texte.local.aucun") },
                ]),
            ...modeles.map((m) => ({ valeur: m, libelle: m })),
          ]}
        />
        <Bouton disabled={charge} onClick={() => void rafraichir(adresse)}>
          {t("texte.ollama.rafraichir")}
        </Bouton>
      </Rangee>
      {(erreur || !adresseLocale(adresse)) && (
        <div className="flex flex-col gap-petit px-large py-moyen">
          {erreur && <Bandeau message={erreur} />}
          {!adresseLocale(adresse) && (
            <p className="flex items-center gap-demi text-second text-encre-titre">
              <Icone symbole="exclamationmark.triangle" cote={14} />
              {t("texte.ollama.distante")}
            </p>
          )}
        </div>
      )}
    </>
  );
};

/** Online service (Handy's providers): provider, address, model, API key. */
const Service = ({
  cleEnregistree,
  recharger,
}: {
  cleEnregistree: boolean;
  recharger: () => void;
}) => {
  const { t } = useTranslation("modeles");
  const {
    settings,
    setPostProcessProvider,
    updatePostProcessBaseUrl,
    updatePostProcessModel,
    updatePostProcessApiKey,
    fetchPostProcessModels,
    postProcessModelOptions,
  } = useSettings();
  const [cle, setCle] = useState("");
  const [saisieCle, setSaisieCle] = useState(false);
  const [erreur, setErreur] = useState<string | null>(null);

  const fournisseurs = settings?.post_process_providers ?? [];
  const id = settings?.post_process_provider_id ?? fournisseurs[0]?.id ?? "";
  const fournisseur = fournisseurs.find((p) => p.id === id);
  const modele = settings?.post_process_models?.[id] ?? "";
  const options = postProcessModelOptions[id] ?? [];
  const [baseUrl, setBaseUrl] = useState(fournisseur?.base_url ?? "");
  useEffect(
    () => setBaseUrl(fournisseur?.base_url ?? ""),
    [fournisseur?.base_url, id],
  );

  const garde = async (travail: () => Promise<unknown>, nom: string) => {
    try {
      await travail();
      setErreur(null);
    } catch (e) {
      console.error(`${nom} failed:`, e);
      setErreur(t("texte.service.echec", { message: String(e) }));
    }
  };

  const enregistrerCle = async () => {
    if (!cle.trim()) return;
    await garde(() => updatePostProcessApiKey(id, cle.trim()), "api key");
    setCle("");
    setSaisieCle(false);
    recharger();
  };

  return (
    <>
      <Rangee libelle={t("texte.service.fournisseur")}>
        <Selecteur
          valeur={id}
          onChange={(v) =>
            void garde(async () => {
              await setPostProcessProvider(v);
              recharger();
            }, "provider")
          }
          options={fournisseurs.map((p) => ({
            valeur: p.id,
            libelle: p.label,
          }))}
        />
      </Rangee>
      {fournisseur?.allow_base_url_edit && (
        <Rangee libelle={t("texte.service.adresse")}>
          <ChampTexte
            className="w-[220px]"
            aria-label={t("texte.service.adresse")}
            value={baseUrl}
            onChange={(e) => setBaseUrl(e.target.value)}
            onBlur={() =>
              baseUrl !== fournisseur.base_url &&
              void garde(
                () => updatePostProcessBaseUrl(id, baseUrl.trim()),
                "base url",
              )
            }
          />
        </Rangee>
      )}
      <Rangee libelle={t("texte.service.modele")}>
        <ChampTexte
          className="w-[200px]"
          list={`modeles-${id}`}
          aria-label={t("texte.service.modele")}
          defaultValue={modele}
          key={`${id}-${modele}`}
          onBlur={(e) =>
            e.target.value !== modele &&
            void garde(
              () => updatePostProcessModel(id, e.target.value.trim()),
              "model",
            )
          }
        />
        <datalist id={`modeles-${id}`}>
          {options.map((m) => (
            <option key={m} value={m} />
          ))}
        </datalist>
        <Bouton
          onClick={() =>
            void garde(() => fetchPostProcessModels(id), "fetch models")
          }
        >
          {t("texte.ollama.rafraichir")}
        </Bouton>
      </Rangee>
      {saisieCle ? (
        <Rangee
          libelle={t("texte.service.cle")}
          aide={t("texte.service.cleAide")}
        >
          <ChampTexte
            type="password"
            autoComplete="off"
            className="w-[220px]"
            aria-label={t("texte.service.cle")}
            value={cle}
            onChange={(e) => setCle(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void enregistrerCle();
            }}
          />
          <Bouton disabled={!cle.trim()} onClick={() => void enregistrerCle()}>
            {t("texte.service.enregistrer")}
          </Bouton>
          <Bouton
            variante="fantome"
            onClick={() => {
              setCle("");
              setSaisieCle(false);
            }}
          >
            {t("texte.service.annuler")}
          </Bouton>
        </Rangee>
      ) : (
        <Ligne
          nom={t("texte.service.cle")}
          detail={
            cleEnregistree
              ? t("texte.service.enregistree")
              : t("texte.service.absente")
          }
        >
          <Bouton onClick={() => setSaisieCle(true)}>
            {cleEnregistree
              ? t("texte.service.remplacer")
              : t("texte.service.saisir")}
          </Bouton>
          {cleEnregistree && (
            <Bouton
              onClick={() =>
                void garde(async () => {
                  await updatePostProcessApiKey(id, "");
                  recharger();
                }, "clear api key")
              }
            >
              {t("texte.service.effacer")}
            </Bouton>
          )}
        </Ligne>
      )}
      {erreur && (
        <div className="px-large py-moyen">
          <Bandeau message={erreur} />
        </div>
      )}
    </>
  );
};

/** What the status says is wrong with the chosen model, if anything. */
const Probleme = ({ statut }: { statut: TextModelStatus | null }) => {
  const { t } = useTranslation("modeles");
  return statut?.problem ? (
    <Bandeau message={t(`texte.problemes.${statut.problem}`)} />
  ) : null;
};

/** The text model of the summaries, titles, questions and modes. */
export const ModeleTexte = () => {
  const { t } = useTranslation("modeles");
  const { reglages, erreur: erreurReglages, modifier } = useMurmur();
  const { erreur, appeler } = useAppel();
  const [statut, setStatut] = useState<TextModelStatus | null>(null);
  const [locaux, setLocaux] = useState<LocalTextModel[]>([]);
  const [essai, setEssai] = useState<TextModelTest | "en cours" | null>(null);

  const recharger = useCallback(async () => {
    const [s, l] = await Promise.all([
      appeler("get_text_model_status", () => commands.getTextModelStatus()),
      appeler("list_local_text_models", () => commands.listLocalTextModels()),
    ]);
    if (s) setStatut(s);
    if (l) setLocaux(l);
  }, [appeler]);
  useEffect(() => {
    void recharger();
  }, [recharger]);

  if (!reglages) {
    return erreurReglages ? (
      <Bandeau message={libelleErreur(t, erreurReglages)} />
    ) : null;
  }
  const tm = reglages.text_model;

  const essayer = async () => {
    setEssai("en cours");
    const r = await appeler("test_text_model", () => commands.testTextModel());
    setEssai(r ?? null);
  };

  return (
    <div className="flex flex-col gap-large">
      {erreur && <Bandeau message={erreur} />}
      {erreurReglages && <Bandeau message={libelleErreur(t, erreurReglages)} />}
      <Groupe titre={t("texte.titre")} note={t("texte.note")}>
        <Rangee libelle={t("texte.source")}>
          <Selecteur
            largeur={280}
            valeur={tm.source}
            onChange={(v) => {
              setEssai(null);
              void modifier((s) => {
                s.text_model.source = v;
              }).then(recharger);
            }}
            options={SOURCES.map((s) => ({
              valeur: s,
              libelle: t(`texte.sources.${s}`),
            }))}
          />
        </Rangee>
        {tm.source === "local" && (
          <Local
            modeles={locaux}
            choisi={tm.local_model}
            statut={statut}
            recharger={() => void recharger()}
            onChoisir={(id) =>
              void modifier((s) => {
                s.text_model.local_model = id;
              }).then(recharger)
            }
          />
        )}
        {tm.source === "ollama" && (
          <Ollama
            adresse={tm.ollama_url}
            modele={tm.ollama_model}
            onAdresse={(a) =>
              void modifier((s) => {
                s.text_model.ollama_url = a;
              }).then(recharger)
            }
            onModele={(m) =>
              void modifier((s) => {
                s.text_model.ollama_model = m;
              }).then(recharger)
            }
          />
        )}
        {tm.source === "remote" && (
          <Service
            cleEnregistree={statut?.api_key_set ?? false}
            recharger={() => void recharger()}
          />
        )}
        <Ligne
          nom={t("texte.essai.titre")}
          detail={
            essai === null
              ? statut?.model
                ? t("texte.essai.modele", { nom: statut.model })
                : t("texte.essai.aucun")
              : undefined
          }
          bas={
            essai === "en cours" ? (
              <Roue libelle={t("texte.essai.enCours")} />
            ) : essai ? (
              <p className="select-text text-corps text-encre-corps">
                {t("texte.essai.reponse", {
                  reponse: essai.answer,
                  ms: essai.elapsed_ms,
                })}
              </p>
            ) : undefined
          }
        >
          <Bouton
            disabled={essai === "en cours"}
            onClick={() => void essayer()}
          >
            {t("texte.essai.bouton")}
          </Bouton>
        </Ligne>
      </Groupe>
      <Probleme statut={statut} />
    </div>
  );
};
