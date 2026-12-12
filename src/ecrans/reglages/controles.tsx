import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useShortcutCapture } from "@/hooks/useShortcutCapture";
import { useOsType } from "@/hooks/useOsType";
import { useSettings } from "@/hooks/useSettings";
import {
  getKeyName,
  keycapLabel,
  MODIFIERS,
  normalizeKey,
} from "@/lib/utils/keyboard";
import { Bouton, ChampTexte, Touches } from "@/ui";

/** "De 0 à 500 ms": the bounds, said in a row's help and under a refused entry. */
export const usePlage = () => {
  const { t, i18n } = useTranslation("reglages");
  return (min: number, max: number, unite?: string) => {
    const nombre = new Intl.NumberFormat(i18n.language);
    return t("nombre.plage", {
      min: nombre.format(min),
      max: nombre.format(max),
      unite: unite ? ` ${unite}` : "",
    });
  };
};

interface ChampNombreProps {
  /** Accessible name of the field. */
  nom: string;
  valeur: number;
  bornes: [number, number];
  unite?: string;
  onChange: (valeur: number) => void;
}

/**
 * Whole number inside bounds (the Mac's ChampNombre). It commits on Enter or
 * on leaving the field; an entry out of bounds is refused with the bounds
 * said next to it, and the old value is kept.
 */
export const ChampNombre = ({
  nom,
  valeur,
  bornes,
  unite,
  onChange,
}: ChampNombreProps) => {
  const plage = usePlage();
  const [texte, setTexte] = useState(String(valeur));
  const [refuse, setRefuse] = useState(false);
  useEffect(() => {
    setTexte(String(valeur));
    setRefuse(false);
  }, [valeur]);

  const valider = () => {
    const lu = Number(texte.trim());
    if (!Number.isInteger(lu) || lu < bornes[0] || lu > bornes[1]) {
      setRefuse(true);
      return;
    }
    setRefuse(false);
    if (lu !== valeur) onChange(lu);
  };

  return (
    <span className="flex items-center gap-petit">
      {refuse && (
        <span role="alert" className="text-second text-encre-titre">
          {plage(bornes[0], bornes[1], unite)}
        </span>
      )}
      <ChampTexte
        aria-label={nom}
        inputMode="numeric"
        invalide={refuse}
        value={texte}
        onChange={(e) => setTexte(e.target.value)}
        onBlur={valider}
        onKeyDown={(e) => {
          if (e.key === "Enter") valider();
        }}
        className="w-[72px] text-end tabular-nums"
      />
      {unite && <span className="text-second text-encre-second">{unite}</span>}
    </span>
  );
};

/** The shortcut button of the Mac: it shows the combination, a click listens. */
const BoutonRaccourci = ({
  titre,
  binding,
  ecoute,
  partiel,
  onClick,
}: {
  titre: string;
  binding: string | null;
  ecoute: boolean;
  partiel: string;
  onClick: () => void;
}) => {
  const { t } = useTranslation("reglages");
  const os = useOsType();
  const touches = (b: string) => keycapLabel(b, os).replace(/ \+ /g, "+");
  return (
    <Bouton
      onClick={onClick}
      aria-label={
        ecoute
          ? t("raccourci.saisie", { titre })
          : t("raccourci.modifier", {
              titre,
              raccourci: binding ? touches(binding) : t("raccourci.aucun"),
            })
      }
      className={ecoute ? "border-surface-contour" : undefined}
    >
      {ecoute ? (
        partiel ? (
          <Touches libelle={touches(partiel)} />
        ) : (
          t("raccourci.invite")
        )
      ) : binding ? (
        <Touches libelle={touches(binding)} />
      ) : (
        t("raccourci.definir")
      )}
    </Bouton>
  );
};

/**
 * The dictation shortcut: Handy's own binding, recorded by its capture hook
 * (global shortcuts suspended while listening). Escape abandons.
 */
export const RaccourciDictee = ({ titre }: { titre: string }) => {
  const os = useOsType();
  const { getSetting, resetBinding } = useSettings();
  const { t } = useTranslation("reglages");
  const { capturing, partial, start, cancel } = useShortcutCapture(
    "transcribe",
    os,
    { escapeCancels: true },
  );
  const binding = getSetting("bindings")?.transcribe;
  return (
    <>
      <BoutonRaccourci
        titre={titre}
        binding={binding?.current_binding ?? null}
        ecoute={capturing}
        partiel={partial}
        onClick={() => (capturing ? cancel() : void start())}
      />
      {!capturing &&
        binding &&
        binding.current_binding !== binding.default_binding && (
          <Bouton
            variante="fantome"
            onClick={() => void resetBinding("transcribe")}
          >
            {t("raccourci.parDefaut")}
          </Bouton>
        )}
    </>
  );
};

/**
 * A shortcut kept in klythi's settings (next mode, marker, notebook): the
 * combination typed in this window, written as a binding ("alt+m"). Escape
 * abandons; the backend refuses a combination it cannot register.
 */
export const RaccourciKlythi = ({
  titre,
  valeur,
  defaut = null,
  onChange,
}: {
  titre: string;
  valeur: string | null;
  /** The shortcut in force when none is set (marker, notebook). */
  defaut?: string | null;
  onChange: (valeur: string | null) => void;
}) => {
  const { t } = useTranslation("reglages");
  const os = useOsType();
  const [ecoute, setEcoute] = useState(false);
  const [partiel, setPartiel] = useState("");
  const rappel = useRef(onChange);
  rappel.current = onChange;

  useEffect(() => {
    if (!ecoute) return;
    const enfoncees = new Set<string>();
    const saisies: string[] = [];
    const bas = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") {
        setEcoute(false);
        return;
      }
      const touche = normalizeKey(getKeyName(e, os));
      enfoncees.add(touche);
      if (!saisies.includes(touche)) saisies.push(touche);
      setPartiel(saisies.join("+"));
    };
    const haut = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      enfoncees.delete(normalizeKey(getKeyName(e, os)));
      if (enfoncees.size || !saisies.length) return;
      // A binding needs a key besides its modifiers.
      if (saisies.every((k) => MODIFIERS.includes(k))) return;
      const tri = [...saisies].sort(
        (a, b) => +!MODIFIERS.includes(a) - +!MODIFIERS.includes(b),
      );
      setEcoute(false);
      rappel.current(tri.join("+"));
    };
    window.addEventListener("keydown", bas, true);
    window.addEventListener("keyup", haut, true);
    return () => {
      window.removeEventListener("keydown", bas, true);
      window.removeEventListener("keyup", haut, true);
    };
  }, [ecoute, os]);

  return (
    <>
      <BoutonRaccourci
        titre={titre}
        binding={valeur ?? defaut}
        ecoute={ecoute}
        partiel={partiel}
        onClick={() => {
          setPartiel("");
          setEcoute((e) => !e);
        }}
      />
      {valeur !== null && !ecoute && (
        <Bouton variante="fantome" onClick={() => onChange(null)}>
          {defaut === null ? t("raccourci.effacer") : t("raccourci.parDefaut")}
        </Bouton>
      )}
    </>
  );
};
