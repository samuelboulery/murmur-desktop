import { expect, test } from "@playwright/test";
import {
  allerA,
  commandesSansFixture,
  ouvrirCoquille,
  ouvrirGalerie,
  RUBRIQUES,
} from "./outils";

// PNG captures at the Mac window's size, 1040 by 700, to compare with the
// Swift app by eye: test-results/captures/<name>.png.
const DOSSIER = "test-results/captures";

for (const plateforme of ["windows", "macos"] as const) {
  for (const { id, nom } of RUBRIQUES) {
    test(`capture ${id} (${plateforme})`, async ({ page }) => {
      await ouvrirCoquille(page, plateforme);
      await allerA(page, nom);
      await page.screenshot({ path: `${DOSSIER}/${plateforme}-${id}.png` });
      expect(await commandesSansFixture(page)).toEqual([]);
    });
  }
}

test("capture galerie", async ({ page }) => {
  await ouvrirGalerie(page);
  await page.screenshot({ path: `${DOSSIER}/galerie.png` });
  await page.screenshot({
    path: `${DOSSIER}/galerie-entiere.png`,
    fullPage: true,
  });

  await page
    .locator('[data-galerie="Onglets, Menu"]')
    .getByRole("button", { name: "Exporter", exact: true })
    .click();
  await expect(page.getByRole("menu")).toBeVisible();
  await page
    .getByRole("menu")
    .screenshot({ path: `${DOSSIER}/galerie-menu.png` });
  await page.keyboard.press("Escape");

  await page.getByRole("button", { name: "Ouvrir le dialogue" }).click();
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/galerie-dialogue.png` });
});
