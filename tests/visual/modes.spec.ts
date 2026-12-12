import { expect, test, type Page } from "@playwright/test";
import { allerA, commandesSansFixture } from "./outils";

// Modes screen: every state in a PNG (test-results/captures/modes-*.png) and
// the art direction rules measured on it. `?modes=erreur` fails the read.
const DOSSIER = "test-results/captures";

const ouvrir = async (page: Page, requete = "") => {
  await page.goto(`/${requete}`);
  await expect(page.locator('[data-coquille="barre-laterale"]')).toBeVisible();
  await allerA(page, "Modes");
};

const reglesDA = async (page: Page) => {
  expect(
    await page.locator('[data-entete-page] [data-variante="plein"]').count(),
    "un seul bouton plein",
  ).toBeLessThanOrEqual(1);
  const ecarts = await page.evaluate(() => {
    const trouves: string[] = [];
    for (const el of Array.from(document.querySelectorAll("main *"))) {
      const s = getComputedStyle(el);
      for (const p of ["color", "background-color", "border-top-color"]) {
        const m = s.getPropertyValue(p).match(/rgba?\((\d+), (\d+), (\d+)/);
        if (m && +m[1] > 150 && +m[1] - Math.max(+m[2], +m[3]) > 80)
          trouves.push(`${el.tagName} ${p}`);
      }
    }
    for (const el of Array.from(
      document.querySelectorAll<HTMLElement>(
        "main button, main input, main select, main textarea",
      ),
    )) {
      const r = el.getBoundingClientRect();
      if (r.width > 0 && (r.width < 24 || r.height < 24))
        trouves.push(
          `petite cible ${el.getAttribute("aria-label") ?? el.textContent}`,
        );
    }
    return trouves;
  });
  expect(ecarts, "rouge ou cible de moins de 24 px").toEqual([]);
};

test("liste et éditeur du mode actif", async ({ page }) => {
  await ouvrir(page);
  const liste = page.getByRole("button", { name: /^Mode (?!actif$)/ });
  await expect(liste).toHaveCount(5);
  await expect(
    page.getByRole("button", { name: "Mode Voix brute, par défaut" }),
  ).toHaveAttribute("aria-pressed", "true");
  await expect(
    page.getByText("Dans l'ordre de « mode suivant »"),
  ).toBeVisible();
  await expect(page.getByRole("button", { name: "Mode actif" })).toBeDisabled();
  await page.screenshot({ path: `${DOSSIER}/modes-liste.png` });
  await page.screenshot({
    path: `${DOSSIER}/modes-liste-entiere.png`,
    fullPage: true,
  });
  await reglesDA(page);
  expect(await commandesSansFixture(page)).toEqual([]);
});

test("mode avec raccourci, app liée et contexte", async ({ page }) => {
  await ouvrir(page);
  await page.getByRole("button", { name: "Mode Courriel" }).click();
  await expect(page.getByRole("textbox", { name: "Nom" })).toHaveValue(
    "Courriel",
  );
  await expect(page.getByText("Outlook")).toBeVisible();
  await expect(
    page.getByRole("switch", { name: /Donner le contexte/ }),
  ).toBeChecked();
  await page.screenshot({
    path: `${DOSSIER}/modes-courriel.png`,
    fullPage: true,
  });
  await reglesDA(page);
});

test("mode à instructions personnelles", async ({ page }) => {
  await ouvrir(page);
  await page.getByRole("button", { name: "Mode Compte rendu" }).click();
  await expect(
    page.getByRole("textbox", { name: "Instructions du mode" }),
  ).toBeVisible();
  await expect(page.getByText("46 sur 2000 caractères.")).toBeVisible();
  await page.screenshot({
    path: `${DOSSIER}/modes-instructions.png`,
    fullPage: true,
  });
  await reglesDA(page);
});

test("enregistrer, et le refus de Rust dit en français", async ({ page }) => {
  await ouvrir(page);
  await page.getByRole("button", { name: "Mode Note" }).click();
  const nom = page.getByRole("textbox", { name: "Nom" });
  const enregistrer = page.getByRole("button", { name: "Enregistrer" });
  await expect(enregistrer).toBeDisabled();

  await nom.fill("");
  await expect(page.getByText("Modifications non enregistrées.")).toBeVisible();
  await enregistrer.click();
  await expect(
    page.getByRole("alert").filter({ hasText: "Mode refusé" }),
  ).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/modes-refus.png`, fullPage: true });

  await nom.fill("Notes de réunion");
  await enregistrer.click();
  await expect(
    page.getByRole("button", { name: "Mode Notes de réunion" }),
  ).toBeVisible();
  await expect(enregistrer).toBeDisabled();

  // The shortcut of Courriel is taken.
  await page.getByRole("button", { name: "Raccourci", exact: true }).click();
  await page.keyboard.press("Control+Alt+M");
  await enregistrer.click();
  await expect(
    page.getByRole("alert").filter({
      hasText: "son raccourci est déjà pris",
    }),
  ).toBeVisible();
  await page.screenshot({
    path: `${DOSSIER}/modes-raccourci-pris.png`,
    fullPage: true,
  });
});

test("ajouter, dupliquer, ordre, activer, supprimer", async ({ page }) => {
  await ouvrir(page);
  await page.getByRole("button", { name: "Ajouter un mode" }).click();
  await expect(
    page.getByRole("button", { name: "Mode Nouveau mode", pressed: true }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: /^Mode (?!actif$)/ }),
  ).toHaveCount(6);
  await page.screenshot({
    path: `${DOSSIER}/modes-nouveau.png`,
    fullPage: true,
  });

  await page.getByRole("button", { name: "Dupliquer" }).click();
  await expect(
    page.getByRole("button", { name: "Mode Nouveau mode (copie)" }),
  ).toBeVisible();

  await page.getByRole("button", { name: "Monter" }).click();
  const noms = await page
    .getByRole("button", { name: /^Mode (?!actif$)/ })
    .evaluateAll((els) => els.map((el) => el.getAttribute("aria-label")));
  expect(noms.slice(-2)).toEqual(
    ["Mode Nouveau mode (copie)", "Mode Nouveau mode"].reverse().reverse(),
  );

  await page.getByRole("button", { name: "Activer", exact: true }).click();
  await expect(
    page.getByRole("button", { name: "Mode Nouveau mode (copie), par défaut" }),
  ).toBeVisible();

  await page.getByRole("button", { name: "Supprimer", exact: true }).click();
  const dialogue = page.getByRole("dialog", {
    name: "Supprimer le mode « Nouveau mode (copie) » ?",
  });
  await expect(dialogue).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/modes-confirmer-suppression.png` });
  await dialogue.getByRole("button", { name: "Supprimer" }).click();
  await expect(
    page.getByRole("button", { name: /^Mode (?!actif$)/ }),
  ).toHaveCount(6);
});

test("apps ouvertes : ajouter puis retirer", async ({ page }) => {
  await ouvrir(page);
  await page.getByRole("button", { name: "Mode Message" }).click();
  await page.getByRole("button", { name: "Ajouter une app…" }).click();
  const apps = page.getByRole("list", { name: "Apps ouvertes" });
  await expect(apps).toBeVisible();
  await expect(apps.getByRole("button", { name: /^Outlook/ })).toBeVisible();
  await page.screenshot({
    path: `${DOSSIER}/modes-apps-ouvertes.png`,
    fullPage: true,
  });
  await apps.getByRole("button", { name: /Bloc-notes/ }).click();
  await expect(
    page.getByRole("button", { name: "Retirer Bloc-notes" }),
  ).toBeVisible();
  await page.getByRole("button", { name: "Retirer Bloc-notes" }).click();
  await expect(
    page.getByRole("button", { name: "Retirer Bloc-notes" }),
  ).toHaveCount(0);
});

test("sur macOS la liste des apps dit pourquoi elle manque", async ({
  page,
}) => {
  await page.goto("/?plateforme=macos");
  await allerA(page, "Modes");
  await page.getByRole("button", { name: "Ajouter une app…" }).click();
  await expect(
    page
      .getByRole("alert")
      .filter({ hasText: "Pas encore disponible sur ce système." }),
  ).toBeVisible();
});

test("erreur de lecture : la phrase du code, et Réessayer", async ({
  page,
}) => {
  await ouvrir(page, "?modes=erreur");
  await expect(page.getByRole("alert")).toContainText(
    "Une erreur est survenue.",
  );
  await expect(page.getByRole("button", { name: "Réessayer" })).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/modes-erreur.png` });
  await reglesDA(page);
});

// A control never leaves its row, at the window's minimum width and in
// English, whose help texts run longer (first launch on a Mac set to English).
for (const { langue, largeur } of [
  { langue: "fr", largeur: 1040 },
  { langue: "fr", largeur: 896 },
  { langue: "en", largeur: 1040 },
  { langue: "en", largeur: 896 },
]) {
  test(`éditeur sans débordement, ${langue}, ${largeur} px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width: largeur, height: 700 });
    await page.goto(`/?langue=${langue}`);
    await expect(
      page.locator('[data-coquille="barre-laterale"]'),
    ).toBeVisible();
    await allerA(page, "Modes");
    await page.waitForTimeout(300);
    const debords = await page.evaluate(() => {
      const trouves: string[] = [];
      const controles = document.querySelectorAll<HTMLElement>(
        "main button, main input, main select, main textarea",
      );
      for (const el of Array.from(controles)) {
        const r = el.getBoundingClientRect();
        if (r.width === 0) continue;
        // The row's group card, or the page when the control is outside one.
        const cadre = (
          el.closest(".rounded-carte") ?? document.querySelector("main")!
        ).getBoundingClientRect();
        if (r.right > cadre.right + 0.5 || r.left < cadre.left - 0.5)
          trouves.push(el.getAttribute("aria-label") ?? el.textContent ?? "");
      }
      return trouves;
    });
    await page.screenshot({
      path: `${DOSSIER}/modes-editeur-${langue}-${largeur}.png`,
      fullPage: true,
    });
    expect(debords, "contrôle hors de son cadre").toEqual([]);
  });
}
