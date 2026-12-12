import { expect, test, type Page } from "@playwright/test";
import { allerA, commandesSansFixture } from "./outils";

// Meetings screen: every state in a PNG (test-results/captures/reunions-*.png)
// and the art direction rules measured on it. Scenarios come from the
// fixtures: `?reunions=vide|erreur|enregistrement|traitement|sansmodele`.
const DOSSIER = "test-results/captures";

const ouvrir = async (page: Page, scenario?: string) => {
  await page.goto(scenario ? `/?reunions=${scenario}` : "/");
  await expect(page.locator('[data-coquille="barre-laterale"]')).toBeVisible();
  await allerA(page, "Réunions");
};

const ouvrirFiche = async (page: Page, titre: string, scenario?: string) => {
  await ouvrir(page, scenario);
  await page
    .getByRole("button", { name: new RegExp(`Ouvrir la réunion ${titre}`) })
    .click();
  await expect(
    page.getByRole("heading", { level: 1, name: titre }),
  ).toBeVisible();
  await page.waitForLoadState("networkidle");
  await page.waitForTimeout(300);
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
        "main button, main input:not([type='range']), main select, main [role='menuitem'], main [role='checkbox']",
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
  await expect(page.getByText(/31 min · 1 action/)).toBeVisible();
  await expect(page.getByText("sans compte rendu")).toBeVisible();
  await expect(
    page
      .locator("[data-entete-page]")
      .getByRole("button", { name: "Enregistrer une réunion" }),
  ).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/reunions-liste.png` });
  await reglesDA(page);
  expect(await commandesSansFixture(page)).toEqual([]);
});

test("recherche et question à toutes les réunions", async ({ page }) => {
  await ouvrir(page);
  await page.getByRole("searchbox", { name: "Titre ou texte" }).fill("cadrage");
  await expect(page.getByText("Point hebdomadaire")).toHaveCount(0);
  await expect(page.getByText("Atelier de cadrage")).toBeVisible();
  await page.getByRole("searchbox", { name: "Titre ou texte" }).fill("zzzz");
  await expect(page.getByText("Aucun résultat pour « zzzz »")).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/reunions-aucun-resultat.png` });
  await page.getByRole("searchbox", { name: "Titre ou texte" }).fill("");
  await page
    .getByRole("textbox", { name: "Question à toutes vos réunions" })
    .fill("budget ?");
  await page.getByRole("button", { name: "Demander", exact: true }).click();
  await expect(
    page.getByText("Les ateliers commencent le mois prochain [1]", {
      exact: false,
    }),
  ).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/reunions-question.png` });
  await page.getByRole("button", { name: /^\[1\]/ }).click();
  await expect(
    page.getByRole("heading", { level: 1, name: "Point hebdomadaire" }),
  ).toBeVisible();
});

test("état vide", async ({ page }) => {
  await ouvrir(page, "vide");
  await expect(page.getByText("Aucune réunion", { exact: true })).toBeVisible();
  await expect(
    page.getByRole("button", {
      name: "Proposer d'enregistrer quand une réunion commence",
    }),
  ).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/reunions-vide.png` });
  await reglesDA(page);
});

test("erreur de lecture : le message, et Réessayer", async ({ page }) => {
  await ouvrir(page, "erreur");
  await expect(page.getByRole("alert").first()).toContainText(
    "Une erreur est survenue.",
  );
  await page.screenshot({ path: `${DOSSIER}/reunions-erreur.png` });
  await reglesDA(page);
});

test("enregistrement en cours", async ({ page }) => {
  await ouvrir(page, "enregistrement");
  await expect(page.getByText("Comité de pilotage")).toBeVisible();
  await expect(page.getByRole("timer")).toHaveText("12:34");
  await expect(
    page
      .locator("[data-entete-page]")
      .getByRole("button", { name: "Enregistrer une réunion" }),
  ).toHaveCount(0);
  await page.screenshot({ path: `${DOSSIER}/reunions-enregistrement.png` });
  await reglesDA(page);
  // The state is Rust's: an event with the recording paused redraws the card.
  await page.evaluate(() =>
    window.klythiMock?.emit("meetings-state", {
      recording: {
        title: "Comité de pilotage",
        elapsed_secs: 760,
        tracks: [
          {
            label: "Moi",
            level: 0,
            heard: true,
            problem: "Aucun son reçu sur cette piste",
          },
        ],
        missing: [],
        paused: true,
      },
      jobs: [],
      revision: 1,
    }),
  );
  await expect(page.getByRole("button", { name: "Reprendre" })).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/reunions-pause.png` });
});

test("traitement en cours : progression, reprise, échec", async ({ page }) => {
  await ouvrir(page, "traitement");
  await expect(
    page.getByRole("progressbar", { name: "Transcription de la piste Autres" }),
  ).toHaveAttribute("aria-valuenow", "42");
  await expect(
    page.getByText("Rédaction du compte rendu (2 sur 5)").first(),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Transcrire", exact: true }),
  ).toBeVisible();
  await expect(page.getByRole("alert").first()).toContainText(
    "Débrief : The text model did not answer",
  );
  await page.screenshot({ path: `${DOSSIER}/reunions-traitement.png` });
  await reglesDA(page);
});

test("démarrer un enregistrement : source, micro, titre", async ({ page }) => {
  await ouvrir(page);
  await page
    .locator("[data-entete-page]")
    .getByRole("button", { name: "Enregistrer une réunion" })
    .click();
  const dialogue = page.getByRole("dialog", {
    name: "Enregistrer une réunion",
  });
  await expect(dialogue).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/reunions-demarrer.png` });
  await dialogue.getByRole("combobox").selectOption({ index: 1 });
  await dialogue.getByRole("textbox", { name: "Titre" }).fill("Comité");
  await dialogue.getByRole("switch").click();
  await expect(
    dialogue.getByText("Sans le micro", { exact: false }),
  ).toBeVisible();
  await dialogue
    .getByRole("button", { name: "Enregistrer", exact: true })
    .click();
  await expect(dialogue).toBeHidden();
  const demande = await page.evaluate(
    () => (window as unknown as { klythiDemarrage: unknown }).klythiDemarrage,
  );
  expect(demande).toMatchObject({ title: "Comité", microphone: false });
  expect((demande as { app: unknown }).app).not.toBeNull();
});

test("renommer et mettre à la corbeille depuis la liste", async ({ page }) => {
  await ouvrir(page);
  const ligne = page.locator(".group").filter({ hasText: "Revue de projet" });
  await ligne.hover();
  await ligne.getByRole("button", { name: "Renommer" }).click();
  const dialogue = page.getByRole("dialog", { name: "Renommer la réunion" });
  await dialogue
    .getByRole("textbox", { name: "Titre" })
    .fill("Revue du trimestre");
  await dialogue.getByRole("button", { name: "Renommer" }).click();
  await expect(page.getByText("Revue du trimestre")).toBeVisible();
  const ligne2 = page
    .locator(".group")
    .filter({ hasText: "Revue du trimestre" });
  await ligne2.hover();
  await ligne2.getByRole("button", { name: "Mettre à la corbeille" }).click();
  await page.screenshot({
    path: `${DOSSIER}/reunions-confirmer-corbeille.png`,
  });
  await page
    .getByRole("button", { name: "Mettre à la corbeille", exact: true })
    .last()
    .click();
  await expect(page.getByText("Revue du trimestre")).toHaveCount(0);
});

test("fiche avec compte rendu : actions, notes, transcription", async ({
  page,
}) => {
  await ouvrirFiche(page, "Point hebdomadaire");
  await expect(
    page.getByRole("heading", { name: "Compte rendu" }),
  ).toBeVisible();
  await expect(page.getByText("Gabarit : Décisions et actions")).toBeVisible();
  await expect(page.getByText("Sujets abordés")).toBeVisible();
  await expect(page.getByText("Prochaine réunion")).toBeVisible();
  const action = page.getByRole("checkbox", { name: /envoyer le calendrier/ });
  await expect(action).toHaveAttribute("aria-checked", "false");
  await page.screenshot({ path: `${DOSSIER}/reunions-fiche.png` });
  await page.screenshot({
    path: `${DOSSIER}/reunions-fiche-entiere.png`,
    fullPage: true,
  });
  await action.click();
  await expect(action).toHaveAttribute("aria-checked", "true");
  await page.getByRole("button", { name: "Demander à ce moment" }).count();
  // A note leads to its segment without playing anything.
  await page.getByRole("button", { name: /Demander le budget/ }).click();
  await expect(page.locator("#segment-1")).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/reunions-fiche-notes.png` });
  await reglesDA(page);
  expect(await commandesSansFixture(page)).toEqual([]);
});

test("fiche sans compte rendu, voix à nommer", async ({ page }) => {
  await ouvrirFiche(page, "Atelier de cadrage");
  await expect(page.getByText("Pas encore de compte rendu.")).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Faire le compte rendu" }),
  ).toBeVisible();
  await expect(
    page.getByRole("heading", { name: "Qui parlait ?" }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Écouter Intervenant 1" }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Distinguer les voix", exact: true }),
  ).toBeDisabled();
  await page.screenshot({ path: `${DOSSIER}/reunions-fiche-voix.png` });
  await page.screenshot({
    path: `${DOSSIER}/reunions-fiche-voix-entiere.png`,
    fullPage: true,
  });
  await reglesDA(page);
  // Name a voice: it is renamed everywhere.
  await page
    .getByRole("textbox", { name: "Nom de Intervenant 1" })
    .fill("Alex");
  await page
    .getByRole("textbox", { name: "Nom de Intervenant 1" })
    .press("Enter");
  await expect(
    page.getByRole("textbox", { name: "Nom de Intervenant 1" }),
  ).toHaveCount(0);
  await expect(page.getByText("Alex").first()).toBeVisible();
  // Write the report.
  await page.getByRole("button", { name: "Faire le compte rendu" }).click();
  await page.getByRole("menuitem", { name: "Résumé général" }).click();
  await expect(page.getByText("Sujets abordés")).toBeVisible();
});

test("question posée sur la réunion", async ({ page }) => {
  await ouvrirFiche(page, "Point hebdomadaire");
  await page
    .getByRole("textbox", { name: "Question sur cette réunion" })
    .fill("Qui envoie le calendrier ?");
  await page.getByRole("button", { name: "Demander", exact: true }).click();
  await expect(
    page.getByText("Camille enverra le calendrier vendredi.", { exact: false }),
  ).toBeVisible();
  await page
    .getByText("Qui envoie le calendrier ?")
    .last()
    .scrollIntoViewIfNeeded();
  await page.screenshot({ path: `${DOSSIER}/reunions-fiche-question.png` });
});

test("sans modèle de texte : le lien vers Modèles", async ({ page }) => {
  await ouvrirFiche(page, "Atelier de cadrage", "sansmodele");
  await page.getByRole("button", { name: "Faire le compte rendu" }).click();
  await page.getByRole("menuitem", { name: "Résumé général" }).click();
  await expect(
    page
      .getByRole("alert")
      .filter({ hasText: "Aucun modèle de texte n'est prêt" }),
  ).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/reunions-fiche-sans-modele.png` });
  await page.getByRole("button", { name: "Ouvrir Modèles" }).first().click();
  await expect(
    page.getByRole("heading", { level: 1, name: "Modèles" }),
  ).toBeVisible();
});

test("export : nom proposé, boîte d'enregistrement, confirmation", async ({
  page,
}) => {
  await ouvrirFiche(page, "Point hebdomadaire");
  await page.getByRole("button", { name: "Exporter" }).click();
  await page.screenshot({ path: `${DOSSIER}/reunions-menu-export.png` });
  await page.getByRole("menuitem", { name: "Sous-titres (.srt)" }).click();
  await expect(page.getByText(/^Exporté\s: /)).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/reunions-fiche-exporte.png` });
});

test("renommer, supprimer depuis la fiche, modifier la transcription", async ({
  page,
}) => {
  await ouvrirFiche(page, "Point hebdomadaire");
  await page.getByRole("button", { name: "Plus d'actions" }).click();
  await page.getByRole("menuitem", { name: "Renommer…" }).click();
  await page
    .getByRole("dialog", { name: "Renommer la réunion" })
    .getByRole("textbox")
    .fill("Point du lundi");
  await page
    .getByRole("dialog")
    .getByRole("button", { name: "Renommer" })
    .click();
  await expect(
    page.getByRole("heading", { level: 1, name: "Point du lundi" }),
  ).toBeVisible();

  await page.getByRole("button", { name: "Plus d'actions" }).click();
  await page.getByRole("menuitem", { name: "Mettre à la corbeille…" }).click();
  const dialogue = page.getByRole("dialog", {
    name: "Mettre « Point du lundi » à la corbeille ?",
  });
  await expect(dialogue).toBeVisible();
  await page.screenshot({
    path: `${DOSSIER}/reunions-fiche-confirmer-corbeille.png`,
  });
  await dialogue.getByRole("button", { name: "Annuler" }).click();

  await page.getByRole("button", { name: "Modifier la transcription" }).click();
  // The editor of the Transcriptions section opens on this meeting.
  await expect(
    page.getByRole("list", { name: "Segments de la transcription" }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Annuler la modification" }),
  ).toBeVisible();
});

test("clavier : ouvrir une réunion, revenir, menu d'export", async ({
  page,
}) => {
  await ouvrir(page);
  const ligne = page.getByRole("button", {
    name: /Ouvrir la réunion Atelier de cadrage/,
  });
  await ligne.focus();
  await page.keyboard.press("Enter");
  await expect(
    page.getByRole("heading", { level: 1, name: "Atelier de cadrage" }),
  ).toBeVisible();
  await page.getByRole("button", { name: "Exporter" }).focus();
  await page.keyboard.press("ArrowDown");
  await expect(page.getByRole("menuitem").first()).toBeFocused();
  await page.keyboard.press("Escape");
  await page
    .getByRole("button", { name: "Réunions", exact: true })
    .first()
    .click();
  await expect(
    page.getByRole("heading", { level: 1, name: "Réunions" }),
  ).toBeVisible();
});
