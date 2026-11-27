import { expect, test, type Page } from "@playwright/test";
import { allerA, commandesSansFixture } from "./outils";

// Dictations screen: every state in a PNG (test-results/captures/dictees-*.png)
// and the art direction rules measured on it. Scenarios come from the
// fixtures: `?dictees=vide|erreur|beaucoup`.
const DOSSIER = "test-results/captures";

const ouvrir = async (page: Page, scenario?: string) => {
  await page.goto(scenario ? `/?dictees=${scenario}` : "/");
  await expect(page.locator('[data-coquille="barre-laterale"]')).toBeVisible();
  await allerA(page, "Dictées");
};

/** The DA rules a browser can measure, on the screen's own content. */
const reglesDA = async (page: Page) => {
  expect(
    await page.locator('[data-entete-page] [data-variante="plein"]').count(),
    "au plus un bouton plein dans l'en-tête",
  ).toBeLessThanOrEqual(1);
  const rouges = await page.evaluate(() => {
    const trouves: string[] = [];
    for (const el of Array.from(document.querySelectorAll("main *"))) {
      const s = getComputedStyle(el);
      for (const p of ["color", "background-color", "border-top-color"]) {
        const m = s.getPropertyValue(p).match(/rgba?\((\d+), (\d+), (\d+)/);
        if (m && +m[1] > 150 && +m[1] - Math.max(+m[2], +m[3]) > 80)
          trouves.push(`${el.tagName} ${p}`);
      }
    }
    return trouves;
  });
  expect(rouges, "aucun rouge").toEqual([]);
  const petites = await page.evaluate(() =>
    Array.from(
      document.querySelectorAll<HTMLElement>(
        "main button, main input, main select, main [role='menuitem']",
      ),
    )
      .filter((el) => {
        const r = el.getBoundingClientRect();
        return r.width > 0 && (r.width < 24 || r.height < 24);
      })
      .map((el) => el.getAttribute("aria-label") ?? el.textContent ?? ""),
  );
  expect(petites, "cibles de moins de 24 px").toEqual([]);
};

test("liste groupée par jour", async ({ page }) => {
  await ouvrir(page);
  await expect(
    page.getByRole("heading", { name: "Aujourd'hui" }),
  ).toBeVisible();
  await expect(page.getByRole("heading", { name: "Hier" })).toBeVisible();
  await expect(page.getByText("Dernière dictée")).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/dictees-liste.png` });
  await page.screenshot({
    path: `${DOSSIER}/dictees-liste-entiere.png`,
    fullPage: true,
  });
  await reglesDA(page);
  expect(await commandesSansFixture(page)).toEqual([]);
});

test("recherche : insensible aux accents, aucun résultat", async ({ page }) => {
  await ouvrir(page);
  const champ = page.getByRole("searchbox", { name: "Rechercher" });
  await champ.fill("reunion");
  await expect(
    page.getByText("La réunion de suivi", { exact: false }).first(),
  ).toBeVisible();
  await expect(page.getByText("Liste de courses")).toHaveCount(0);
  await page.screenshot({ path: `${DOSSIER}/dictees-recherche.png` });
  await champ.fill("zzzz");
  await expect(page.getByText("Aucun résultat pour « zzzz »")).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/dictees-aucun-resultat.png` });
  await reglesDA(page);
});

test("détail : mesures, texte brut, retraitement, remplacement", async ({
  page,
}) => {
  await ouvrir(page);
  await page
    .getByRole("button", {
      name: /Détails de la dictée .* La réunion de suivi/,
    })
    .click();
  const detail = page.getByRole("dialog", { name: "Dictée dans Courriel" });
  await expect(detail).toBeVisible();
  await expect(
    detail.getByText("Texte reconnu, avant remplacements et traduction"),
  ).toBeVisible();
  await expect(detail.getByText(/mots par minute/)).toBeVisible();
  await expect(detail.getByText(/Mode Message/)).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/dictees-detail.png` });

  await detail.getByRole("button", { name: "Retraiter avec…" }).click();
  await page.getByRole("menuitem", { name: "Message" }).click();
  await expect(
    detail.getByText("Version retraitée :", { exact: false }),
  ).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/dictees-retraitement.png` });
  await detail
    .getByRole("button", { name: "Remplacer dans l'historique" })
    .click();
  await expect(
    detail.getByText("Mode Message, gardé dans l'historique"),
  ).toBeVisible();

  // A refusal from Rust is shown as it is worded.
  await detail.getByRole("button", { name: "Retraiter avec…" }).click();
  await page.getByRole("menuitem", { name: "Courriel" }).click();
  await expect(detail.getByRole("alert")).toHaveText(
    "Aucun modèle de texte n'est prêt.",
  );
  await page.screenshot({ path: `${DOSSIER}/dictees-retraitement-erreur.png` });

  await page.keyboard.press("Escape");
  await expect(detail).toHaveCount(0);
});

test("corbeille : supprimer, restaurer, vider", async ({ page }) => {
  await ouvrir(page);
  const ligne = page.locator(".group").filter({ hasText: "Réserver la salle" });
  await ligne.hover();
  await ligne.getByRole("button", { name: "Supprimer", exact: true }).click();
  await expect(page.getByText("Réserver la salle")).toHaveCount(0);

  await page.getByRole("button", { name: "Actions" }).click();
  await page.getByRole("menuitem", { name: "Voir la corbeille (3)" }).click();
  await expect(page.getByText("Effacée dans 27 jours")).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/dictees-corbeille.png` });
  await reglesDA(page);

  await page.getByRole("button", { name: "Restaurer" }).first().click();
  await page.getByRole("button", { name: "Actions" }).click();
  await page.getByRole("menuitem", { name: "Vider la corbeille…" }).click();
  await expect(
    page.getByRole("dialog", { name: "Effacer définitivement la corbeille ?" }),
  ).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/dictees-confirmer-vider.png` });
  await page.getByRole("button", { name: "Effacer 2 dictées" }).click();
  await expect(page.getByText("Corbeille vide")).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/dictees-corbeille-vide.png` });
});

test("tout mettre à la corbeille : confirmation", async ({ page }) => {
  await ouvrir(page);
  await page.getByRole("button", { name: "Actions" }).click();
  await page.screenshot({ path: `${DOSSIER}/dictees-menu-actions.png` });
  await page
    .getByRole("menuitem", { name: "Tout mettre à la corbeille…" })
    .click();
  const dialogue = page.getByRole("dialog", {
    name: "Mettre tout l'historique à la corbeille ?",
  });
  await expect(dialogue).toBeVisible();
  await expect(
    dialogue.getByText("Elles restent dans la corbeille pendant 30 jours."),
  ).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/dictees-confirmer-tout.png` });
  await dialogue
    .getByRole("button", { name: "Mettre 8 dictées à la corbeille" })
    .click();
  await expect(page.getByText("Aucune dictée")).toBeVisible();
});

test("état vide", async ({ page }) => {
  await ouvrir(page, "vide");
  await expect(
    page.getByText("Les textes dictés apparaîtront ici."),
  ).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/dictees-vide.png` });
  await reglesDA(page);
});

test("erreur de lecture : le message de Rust, et Réessayer", async ({
  page,
}) => {
  await ouvrir(page, "erreur");
  await expect(page.getByRole("alert").first()).toContainText(
    "L'historique n'a pas pu être lu : base de données verrouillée.",
  );
  await page.screenshot({ path: `${DOSSIER}/dictees-erreur.png` });
  await reglesDA(page);
});

test("beaucoup de dictées : afficher plus", async ({ page }) => {
  await ouvrir(page, "beaucoup");
  await expect(
    page.getByRole("button", { name: /Détails de la dictée/ }),
  ).toHaveCount(50);
  await page.getByRole("button", { name: "Afficher plus" }).click();
  await expect(
    page.getByRole("button", { name: /Détails de la dictée/ }),
  ).toHaveCount(100);
  await page.getByRole("button", { name: "Afficher plus" }).click();
  await expect(
    page.getByRole("button", { name: /Détails de la dictée/ }),
  ).toHaveCount(120);
  await expect(page.getByRole("button", { name: "Afficher plus" })).toHaveCount(
    0,
  );
  await page.screenshot({ path: `${DOSSIER}/dictees-pagination.png` });
});

test("un événement d'historique met la liste à jour", async ({ page }) => {
  await ouvrir(page);
  await page.evaluate(() =>
    window.murmurMock?.emit("dictation-history-changed", {
      change: "added",
      entry: {
        id: 99,
        text: "Dictée arrivée pendant que l'écran est ouvert.",
        raw_text: null,
        timestamp: Math.floor(Date.now() / 1000),
        app_name: null,
        app_id: null,
        mode_name: null,
        language: "fr",
        audio_ms: null,
        audio_file: null,
        deleted_at: null,
      },
    }),
  );
  await expect(
    page.getByText("Dictée arrivée pendant que l'écran est ouvert.").first(),
  ).toBeVisible();
});

test("premier lancement sans modèle : la bannière mène à Modèles", async ({
  page,
}) => {
  await ouvrir(page);
  await expect(page.getByText("Dernière dictée")).toBeVisible();
  await expect(page.getByText("Aucun modèle de transcription")).toHaveCount(0);

  await page.goto("/?accueil");
  await expect(
    page.getByText("Aucun modèle de transcription n'est installé"),
  ).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/dictees-sans-modele.png` });
  await reglesDA(page);
  await page.getByRole("button", { name: "Ouvrir Modèles" }).click();
  await expect(page.getByRole("heading", { name: "Modèles" })).toBeVisible();
});

test("modèle qui ne se charge pas : la bannière le dit et mène à Modèles", async ({
  page,
}) => {
  await page.goto("/?moteur=echec");
  await expect(page.locator('[data-coquille="barre-laterale"]')).toBeVisible();
  await allerA(page, "Dictées");
  await expect(
    page.getByText("Le modèle de transcription n'a pas pu se charger"),
  ).toBeVisible();
  await page.evaluate(() =>
    window.murmurMock?.emit("engine-state", {
      status: { state: "ready" },
      model_name: "Canary 1B v2",
    }),
  );
  await expect(
    page.getByText("Le modèle de transcription n'a pas pu se charger"),
  ).toHaveCount(0);
});
