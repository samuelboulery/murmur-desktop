import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Copy, Minus, Square, X } from "lucide-react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { type } from "@tauri-apps/plugin-os";
import { notify } from "@/stores/noticeStore";

const BOUTON =
  "focus-contour mouvement-doux grid h-full w-[46px] cursor-default place-items-center text-encre-second transition-colors hover:bg-surface-survol hover:text-encre-titre";

/**
 * Top strip of the undecorated window: the whole strip drags the window. On
 * Windows it carries minimize, maximize and close; on macOS the native traffic
 * lights stay (titleBarStyle "Overlay") and nothing is drawn. The buttons only
 * show once the window is known to have no native decorations.
 */
export const BarreTitre = () => {
  const { t } = useTranslation("commun");
  const [boutons, setBoutons] = useState(false);
  const [agrandie, setAgrandie] = useState(false);

  useEffect(() => {
    if (type() !== "windows") return;
    const fenetre = getCurrentWindow();
    let actif = true;
    const lire = async () => {
      const [decoree, maximisee] = await Promise.all([
        fenetre.isDecorated(),
        fenetre.isMaximized(),
      ]);
      if (!actif) return;
      setBoutons(!decoree);
      setAgrandie(maximisee);
    };
    const signaler = (erreur: unknown) =>
      notify({
        title: t("fenetre.erreur"),
        detail: String(erreur),
        level: "error",
      });
    lire().catch(signaler);
    const ecoute = fenetre.onResized(() => lire().catch(signaler));
    return () => {
      actif = false;
      ecoute.then((arreter) => arreter()).catch(signaler);
    };
  }, [t]);

  const agir = (action: () => Promise<void>) => () =>
    action().catch((erreur: unknown) =>
      notify({
        title: t("fenetre.erreur"),
        detail: String(erreur),
        level: "error",
      }),
    );
  const fenetre = getCurrentWindow;

  return (
    <div
      data-tauri-drag-region
      data-coquille="barre-titre"
      className="absolute inset-x-0 top-0 z-30 flex h-titre justify-end"
    >
      {boutons && (
        <div className="flex h-full">
          <button
            type="button"
            aria-label={t("fenetre.reduire")}
            onClick={agir(() => fenetre().minimize())}
            className={BOUTON}
          >
            <Minus size={14} strokeWidth={1.25} aria-hidden="true" />
          </button>
          <button
            type="button"
            aria-label={
              agrandie ? t("fenetre.restaurer") : t("fenetre.agrandir")
            }
            onClick={agir(() => fenetre().toggleMaximize())}
            className={BOUTON}
          >
            {agrandie ? (
              <Copy
                size={12}
                strokeWidth={1.25}
                aria-hidden="true"
                className="-scale-x-100"
              />
            ) : (
              <Square size={11} strokeWidth={1.25} aria-hidden="true" />
            )}
          </button>
          <button
            type="button"
            aria-label={t("fenetre.fermer")}
            onClick={agir(() => fenetre().close())}
            className={`${BOUTON} hover:bg-surface-selection`}
          >
            <X size={15} strokeWidth={1.25} aria-hidden="true" />
          </button>
        </div>
      )}
    </div>
  );
};
