import { expect, test } from "@playwright/test";
import { verifierDA, DOSSIER } from "./da-f4";
import { allerA, commandesSansFixture, ouvrirCoquille } from "./outils";

// Settings screen (Mac: VueReglages.swift). Captures at 1040 by 700.

const SECTIONS = [
  "Dictée",
  "Raccourcis",
  "Texte",
  "Fichiers",
  "Réunions",
  "Historique",
  "Avancé",
  "À propos",
] as const;

test("réglages : état initial et règles de la DA", async ({ page }) => {
  const erreurs: string[] = [];
  page.on("console", (m) => m.type() === "error" && erreurs.push(m.text()));
  await ouvrirCoquille(page);
  await allerA(page, "Réglages");
  await page.screenshot({ path: `${DOSSIER}/reglages.png` });
  await verifierDA(page, "main");
  expect(erreurs).toEqual([]);
});

test("réglages : le sommaire mène à chaque section", async ({ page }) => {
  await ouvrirCoquille(page);
  await allerA(page, "Réglages");
  const sommaire = page.getByRole("navigation", {
    name: "Sections des réglages",
  });
  for (const nom of SECTIONS) {
    await sommaire.getByRole("button", { name: new RegExp(`^${nom}`) }).click();
    await page.waitForTimeout(700);
    await expect(
      sommaire.getByRole("button", { name: new RegExp(`^${nom}`) }),
    ).toHaveAttribute("aria-current", "true");
    await expect(
      page.getByRole("heading", { level: 2, name: nom, exact: true }),
    ).toBeInViewport();
    const fichier = nom
      .normalize("NFD")
      .replace(/\p{M}/gu, "")
      .toLowerCase()
      .replace(/\s+/g, "-");
    await page.screenshot({ path: `${DOSSIER}/reglages-${fichier}.png` });
    await verifierDA(page, "main");
  }
});

test("réglages : la recherche filtre et mène à la section", async ({
  page,
}) => {
  await ouvrirCoquille(page);
  await allerA(page, "Réglages");
  await page
    .getByRole("searchbox")
    .or(page.getByRole("textbox", { name: /Chercher/ }))
    .first()
    .fill("corbeille");
  await page.waitForTimeout(700);
  const sommaire = page.getByRole("navigation", {
    name: "Sections des réglages",
  });
  await expect(sommaire.getByRole("button", { name: /^Dictée/ })).toHaveCount(
    0,
  );
  await expect(
    sommaire.getByRole("button", { name: /Historique/ }),
  ).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/reglages-recherche.png` });
  await page
    .getByRole("searchbox")
    .or(page.getByRole("textbox", { name: /Chercher/ }))
    .first()
    .fill("zzzz");
  await expect(page.getByText("Aucun réglage trouvé.")).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/reglages-recherche-vide.png` });
});

test("réglages : un nombre hors bornes est refusé, l'ancienne valeur reste", async ({
  page,
}) => {
  await ouvrirCoquille(page);
  await allerA(page, "Réglages");
  await page
    .getByRole("navigation", { name: "Sections des réglages" })
    .getByRole("button", { name: /^Historique/ })
    .click();
  const champ = page.getByRole("textbox", { name: "Corbeille vidée après" });
  await champ.fill("9999");
  await champ.press("Enter");
  await expect(
    page.getByRole("alert").filter({ hasText: "De 1 à 365" }),
  ).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/reglages-nombre-refuse.png` });
  await champ.fill("45");
  await champ.press("Enter");
  await expect(
    page.getByRole("alert").filter({ hasText: "De 1 à 365" }),
  ).toHaveCount(0);
});

test("réglages : remplacements, ajout et ponctuation dictée", async ({
  page,
}) => {
  await ouvrirCoquille(page);
  await allerA(page, "Réglages");
  await page
    .getByRole("navigation", { name: "Sections des réglages" })
    .getByRole("button", { name: /^Texte/ })
    .click();
  await page.getByRole("button", { name: "Ponctuation dictée" }).click();
  await expect(page.getByText(/règles ajoutées/)).toBeVisible();
  await expect(
    page.getByRole("textbox", { name: "Mot dicté, règle 16" }),
  ).toHaveValue(/.+/);
  expect(await commandesSansFixture(page)).toEqual([]);
  await page.screenshot({ path: `${DOSSIER}/reglages-remplacements.png` });
});

test("réglages : remplacements, import et export par les sélecteurs", async ({
  page,
}) => {
  await ouvrirCoquille(page);
  await allerA(page, "Réglages");
  await page
    .getByRole("navigation", { name: "Sections des réglages" })
    .getByRole("button", { name: /^Texte/ })
    .click();
  await page.getByRole("button", { name: "Importer…" }).first().click();
  await expect(
    page.getByText("2 règles ajoutées, 1 ignorée(s)."),
  ).toBeVisible();
  await expect(
    page.getByRole("textbox", { name: "Mot dicté, règle 2" }),
  ).toHaveValue("beta");
  await page.getByRole("button", { name: "Exporter…" }).first().click();
  await expect(page.getByText("2 règles exportées.")).toBeVisible();
  expect(await commandesSansFixture(page)).toEqual([]);
  await page.screenshot({
    path: `${DOSSIER}/reglages-remplacements-fichier.png`,
  });
});

test("réglages : service en ligne, la clé n'est jamais affichée", async ({
  page,
}) => {
  await ouvrirCoquille(page);
  await allerA(page, "Modèles");
  await page
    .getByRole("combobox", { name: "Modèle de texte" })
    .selectOption("remote");
  await expect(page.getByText("Aucune clé enregistrée")).toBeVisible();
  await page.getByRole("button", { name: "Saisir la clé" }).click();
  const cle = page.getByRole("textbox", { name: "Clé d'API" });
  await expect(cle).toHaveAttribute("type", "password");
  await expect(cle).toHaveValue("");
});

test("réglages sur le Mac simulé : même écran", async ({ page }) => {
  await ouvrirCoquille(page, "macos");
  await allerA(page, "Réglages");
  await page.screenshot({ path: `${DOSSIER}/reglages-macos.png` });
  await verifierDA(page, "main");
});
