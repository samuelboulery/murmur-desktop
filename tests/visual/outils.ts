import { expect, type Page } from "@playwright/test";

/** The six sections, by their French sidebar label, with a file-safe id. */
export const RUBRIQUES = [
  { id: "dictees", nom: "Dictées" },
  { id: "modes", nom: "Modes" },
  { id: "transcriptions", nom: "Transcriptions" },
  { id: "reunions", nom: "Réunions" },
  { id: "reglages", nom: "Réglages" },
  { id: "modeles", nom: "Modèles" },
] as const;

/** Opens the main window on the simulated backend and waits for the shell. */
export const ouvrirCoquille = async (
  page: Page,
  plateforme: "windows" | "macos" = "windows",
) => {
  await page.goto(plateforme === "macos" ? "/?plateforme=macos" : "/");
  await expect(page.locator('[data-coquille="barre-laterale"]')).toBeVisible();
};

export const allerA = async (page: Page, nom: string) => {
  await page.getByRole("button", { name: nom, exact: true }).click();
  await expect(
    page.getByRole("heading", { level: 1, name: nom }),
  ).toBeVisible();
  // Let fetched data land and the screen settle.
  await page.waitForLoadState("networkidle");
  await page.waitForTimeout(300);
};

export const ouvrirGalerie = async (page: Page) => {
  await page.goto("/?galerie");
  await expect(
    page.getByRole("heading", { level: 1, name: "Galerie" }),
  ).toBeVisible();
};

/** Commands the screens called without a fixture (src/dev/fixtures). */
export const commandesSansFixture = (page: Page) =>
  page.evaluate(() => window.murmurMock?.missing() ?? ["mock absent"]);
