import { useId, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { AudioLines, HardDrive } from "lucide-react";
import { Bouton, Groupe, Icone } from "@/ui";
import { BarreTitre } from "./BarreTitre";
import { Fond } from "./Shell";

const CLE = "murmur.bienvenue.vue";

/**
 * True once the welcome was read on this machine. Under the simulated
 * backend the welcome only shows when asked for (`?bienvenue`), so that every
 * other test opens on the app.
 */
export const bienvenueVue = (): boolean => {
  if (import.meta.env.VITE_MOCK)
    return !new URLSearchParams(location.search).has("bienvenue");
  try {
    return localStorage.getItem(CLE) === "1";
  } catch (e) {
    console.warn("the welcome's note could not be read:", e);
    return true;
  }
};

const noter = () => {
  try {
    localStorage.setItem(CLE, "1");
  } catch (e) {
    console.warn("the welcome's note could not be kept:", e);
  }
};

const Ligne = ({
  icone,
  titre,
  aide,
}: {
  icone: ReactNode;
  titre: string;
  aide: string;
}) => {
  const id = useId();
  return (
    <div
      role="group"
      aria-labelledby={`${id}-titre`}
      aria-describedby={`${id}-aide`}
      className="flex items-center gap-moyen px-large py-moyen"
    >
      <span
        aria-hidden="true"
        className="grid size-8 shrink-0 place-items-center rounded-icone bg-surface-repos text-encre-second"
      >
        {icone}
      </span>
      <span className="flex min-w-0 flex-1 flex-col gap-fin">
        <span id={`${id}-titre`} className="text-corps text-encre-titre">
          {titre}
        </span>
        <span id={`${id}-aide`} className="text-second text-encre-second">
          {aide}
        </span>
      </span>
    </div>
  );
};

/**
 * First launch on Windows and Linux, which ask for no permission: says what
 * murmur listens to and that it stays on the machine, before anything is
 * recorded. The Mac says it on its permissions screen (`Autorisations`).
 */
export const Bienvenue = ({ onTerminer }: { onTerminer: () => void }) => {
  const { t } = useTranslation("reglages");
  return (
    <div className="relative isolate flex h-screen cursor-default select-none overflow-hidden text-corps text-encre-corps">
      <Fond />
      <BarreTitre />
      <main className="relative flex min-w-0 flex-1 overflow-y-auto pt-titre">
        <div className="m-auto flex w-full max-w-[560px] flex-col gap-page px-page py-bloc animate-ecran">
          <header className="flex flex-col gap-serre">
            <p className="text-legende uppercase text-encre-faible">
              {t("accueil.premier.legende")}
            </p>
            <h1 className="text-titre-page text-encre-titre">
              {t("accueil.premier.titre")}
            </h1>
            <p className="text-corps leading-[19px] text-encre-second">
              {t("accueil.premier.texte")}
            </p>
          </header>
          <Groupe titre={t("accueil.premier.ecoute")}>
            <Ligne
              icone={<Icone symbole="mic" cote={16} />}
              titre={t("accueil.premier.micro")}
              aide={t("accueil.premier.microAide")}
            />
            <Ligne
              icone={<AudioLines size={16} strokeWidth={1.5} />}
              titre={t("accueil.premier.son")}
              aide={t("accueil.premier.sonAide")}
            />
          </Groupe>
          <Groupe titre={t("accueil.premier.garde")}>
            <Ligne
              icone={<HardDrive size={16} strokeWidth={1.5} />}
              titre={t("accueil.premier.local")}
              aide={t("accueil.premier.localAide")}
            />
            <Ligne
              icone={<Icone symbole="cpu" cote={16} />}
              titre={t("accueil.premier.modeles")}
              aide={t("accueil.premier.modelesAide")}
            />
          </Groupe>
          <div className="flex justify-end">
            <Bouton
              variante="plein"
              autoFocus
              onClick={() => {
                noter();
                onTerminer();
              }}
            >
              {t("accueil.premier.continuer")}
            </Bouton>
          </div>
        </div>
      </main>
    </div>
  );
};
