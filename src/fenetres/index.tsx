// Mounts one small window instead of the main shell: `index.html?fenetre=pastille`
// (or `carnet`, `panneau`) and the HUD's own entry (src/overlay). Each window
// loads only its own code; the page is transparent, the window draws its surface.
import { lazy, StrictMode, Suspense, type ComponentType } from "react";
import ReactDOM from "react-dom/client";
import "../App.css";
import "./fenetres.css";
import "../i18n";

export const FENETRES = ["hud", "pastille", "carnet", "panneau"] as const;
export type Fenetre = (typeof FENETRES)[number];

/** `?fenetre=` of the URL, checked: null for the main window or a value it does not know. */
export const fenetreDemandee = (recherche: string): Fenetre | null => {
  const nom = new URLSearchParams(recherche).get("fenetre");
  return FENETRES.find((f) => f === nom) ?? null;
};

const VUES: Record<Fenetre, () => Promise<{ default: ComponentType }>> = {
  hud: () => import("./hud/Hud").then((m) => ({ default: m.Hud })),
  pastille: () =>
    import("./pastille/Pastille").then((m) => ({ default: m.Pastille })),
  carnet: () => import("./carnet/Carnet").then((m) => ({ default: m.Carnet })),
  panneau: () =>
    import("./panneau/Panneau").then((m) => ({ default: m.Panneau })),
};

export const monter = (fenetre: Fenetre) => {
  const racine = document.getElementById("root");
  if (!racine) throw new Error(`fenetres: no #root to mount ${fenetre}`);
  // Transparent page: the capsule, the bubble and the panels draw their own
  // rounded surface; the corners show what is behind the window.
  // Inline: App.css paints :root outside any layer, over a utility class.
  for (const el of [document.documentElement, document.body, racine]) {
    el.style.background = "transparent";
    el.style.overflow = "hidden";
  }
  // A floating window over other apps: no webview menu on a stray right-click.
  if (import.meta.env.PROD) {
    window.addEventListener("contextmenu", (e) => e.preventDefault());
  }
  const Vue = lazy(VUES[fenetre]);
  ReactDOM.createRoot(racine).render(
    <StrictMode>
      <Suspense fallback={null}>
        <Vue />
      </Suspense>
    </StrictMode>,
  );
};
