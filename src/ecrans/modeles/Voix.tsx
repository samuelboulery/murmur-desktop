import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  commands,
  events,
  type AuxModel,
  type KnownPerson,
  type VoicesStatus,
} from "@/bindings";
import { libelleErreur } from "@/ecrans/reglages/erreur";
import { useKlythi } from "@/ecrans/reglages/useKlythi";
import {
  Bandeau,
  BarreDouce,
  Bouton,
  Groupe,
  Interrupteur,
  Rangee,
} from "@/ui";
import { formatOctets } from "./format";
import { Ligne } from "./Ligne";
import { useTelechargements } from "./telechargements";

/** The two voice models, and the people the meetings learned to recognise. */
export const Voix = () => {
  const { t, i18n } = useTranslation("modeles");
  const { reglages, modifier } = useKlythi();
  const [statut, setStatut] = useState<VoicesStatus | null>(null);
  const [modeles, setModeles] = useState<AuxModel[]>([]);
  const [personnes, setPersonnes] = useState<KnownPerson[]>([]);
  const [erreur, setErreur] = useState<string | null>(null);

  const echec = useCallback(
    (nom: string, e: unknown) => {
      console.error(`${nom} failed:`, e);
      setErreur(libelleErreur(t, e));
    },
    [t],
  );

  const recharger = useCallback(async () => {
    try {
      const [s, m, p] = await Promise.all([
        commands.getVoicesStatus(),
        commands.listAuxModels(),
        commands.listKnownPeople(),
      ]);
      if (s.status === "ok") setStatut(s.data);
      else echec("get_voices_status", s.error);
      if (m.status === "ok") setModeles(m.data);
      else echec("list_aux_models", m.error);
      if (p.status === "ok") setPersonnes(p.data);
      else echec("list_known_people", p.error);
    } catch (e) {
      echec("voices", String(e));
    }
  }, [echec]);

  useEffect(() => {
    void recharger();
    const ecoute = events.knownPeopleChanged.listen((e) =>
      setPersonnes(e.payload.people),
    );
    ecoute.catch((err) => console.error("known-people listener failed:", err));
    return () => {
      void ecoute.then((off) => off()).catch(() => undefined);
    };
  }, [recharger]);

  const { etats, demarre } = useTelechargements(
    "voice",
    () => void recharger(),
  );

  const appel = async (
    nom: string,
    commande: () => Promise<
      { status: "ok" } | { status: "error"; error: unknown }
    >,
  ) => {
    try {
      const r = await commande();
      if (r.status === "error") echec(nom, r.error);
      else setErreur(null);
    } catch (e) {
      echec(nom, String(e));
    }
    await recharger();
  };

  const toutInstalle = modeles.length > 0 && modeles.every((m) => m.installed);
  const octets = modeles.reduce((n, m) => n + m.size_bytes, 0);
  const taille = formatOctets(octets, i18n.language);
  const enCours = modeles.some(
    (m) =>
      m.downloading ||
      etats[m.id]?.state === "downloading" ||
      etats[m.id]?.state === "verifying",
  );
  // The whole of the two downloads, as one bar.
  const recu = modeles.reduce((n, m) => {
    const e = etats[m.id];
    return (
      n +
      (m.installed
        ? m.size_bytes
        : e?.state === "downloading"
          ? e.downloaded_bytes
          : 0)
    );
  }, 0);
  const echoue = Object.values(etats).find((e) => e.state === "failed");

  return (
    <div className="flex flex-col gap-large">
      {erreur && <Bandeau message={erreur} />}
      <Groupe titre={t("voix.titre")} note={t("voix.note")}>
        {statut && !statut.tool_found && (
          <p className="px-large py-moyen text-corps text-encre-titre">
            {t("voix.outilAbsent")}
          </p>
        )}
        {enCours ? (
          <Ligne
            nom={t("voix.modeles")}
            bas={
              <BarreDouce
                libelle={t("voix.telechargement")}
                valeur={octets > 0 ? recu / octets : undefined}
              />
            }
          >
            <Bouton
              onClick={() =>
                void appel("cancel_aux_models_download", () =>
                  commands.cancelAuxModelsDownload(),
                )
              }
            >
              {t("voix.annuler")}
            </Bouton>
          </Ligne>
        ) : (
          <Ligne
            nom={t("voix.modeles")}
            detail={
              toutInstalle ? t("voix.telecharges", { taille }) : undefined
            }
          >
            {toutInstalle ? (
              <Bouton
                onClick={() =>
                  void appel("delete_aux_models", () =>
                    commands.deleteAuxModels(),
                  )
                }
              >
                {t("voix.supprimer")}
              </Bouton>
            ) : (
              <Bouton
                onClick={() => {
                  modeles
                    .filter((m) => !m.installed)
                    .forEach((m) => demarre(m.id));
                  void appel("download_aux_models", () =>
                    commands.downloadAuxModels(),
                  );
                }}
              >
                {t("voix.telecharger", { taille })}
              </Bouton>
            )}
          </Ligne>
        )}
        {echoue?.state === "failed" && (
          <div className="px-large py-moyen">
            <Bandeau message={t("voix.echec", { message: echoue.message })} />
          </div>
        )}
        {reglages && (
          <Rangee
            libelle={t("voix.reconnaitre")}
            aide={t("voix.reconnaitreAide")}
          >
            <Interrupteur
              actif={reglages.meeting.recognize_voices}
              onChange={(v) =>
                void modifier((s) => {
                  s.meeting.recognize_voices = v;
                })
              }
            />
          </Rangee>
        )}
        {personnes.map((p) => (
          <Ligne key={p.name} nom={p.name} detail={t("voix.connue")}>
            <Bouton
              aria-label={t("voix.oublierNom", { nom: p.name })}
              onClick={() =>
                void appel("forget_known_person", () =>
                  commands.forgetKnownPerson(p.name),
                )
              }
            >
              {t("voix.oublier")}
            </Bouton>
          </Ligne>
        ))}
      </Groupe>
    </div>
  );
};
