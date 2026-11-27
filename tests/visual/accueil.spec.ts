import { expect, test, type Page } from "@playwright/test";
import { verifierDA, DOSSIER } from "./da-f4";
import { commandesSansFixture } from "./outils";

// First launch (Mac: VuePermissions.swift). `?accueil` simulates a new user,
// `&micro=refuse` a Windows microphone that is denied.

const ouvrir = async (page: Page, requete = "?accueil") => {
  await page
    .evaluate(() => localStorage.removeItem("murmur.onboarding"))
    .catch(() => undefined);
  await page.goto(`/${requete}`);
  await expect(page.locator("[data-accueil]")).toBeVisible();
};

test("accueil : choix du modèle, téléchargement, raccourci", async ({
  page,
}) => {
  const erreurs: string[] = [];
  page.on("console", (m) => m.type() === "error" && erreurs.push(m.text()));
  await ouvrir(page);
  await expect(
    page.getByRole("heading", {
      level: 1,
      name: "Choisir le modèle de transcription",
    }),
  ).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/accueil-modele.png` });
  await verifierDA(page, "[data-accueil]", "never");

  const continuer = page.getByRole("button", { name: "Continuer" });
  await expect(continuer).toBeDisabled();

  await page
    .getByRole("button", { name: /^Télécharger/ })
    .first()
    .click();
  await expect(continuer).toBeEnabled();
  await page.evaluate(() =>
    window.murmurMock?.emit("model-download-progress", {
      model_id: "canary-1b-v2",
      downloaded: 560_000_000,
      total: 1_400_000_000,
      percentage: 40,
      bytes_per_sec: 5_000_000,
    }),
  );
  await expect(page.getByRole("progressbar")).toHaveAttribute(
    "aria-valuenow",
    "40",
  );
  await page.screenshot({ path: `${DOSSIER}/accueil-telechargement.png` });

  await continuer.click();
  await expect(
    page.getByRole("heading", { level: 1, name: "Votre raccourci" }),
  ).toBeVisible();
  await expect(page.getByText(/Le modèle se télécharge encore/)).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/accueil-raccourci-attente.png` });

  await page.evaluate(() =>
    window.murmurMock?.emit("model-download-complete", "canary-1b-v2"),
  );
  await expect(
    page.getByText("Modèle prêt, sur cet ordinateur."),
  ).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/accueil-raccourci.png` });
  await verifierDA(page, "[data-accueil]", "never");

  await page.getByRole("button", { name: "Ouvrir murmur" }).click();
  await expect(page.locator('[data-coquille="barre-laterale"]')).toBeVisible();
  expect(await commandesSansFixture(page)).toEqual([]);
  expect(erreurs).toEqual([]);
});

test("accueil : le micro refusé ouvre d'abord l'écran des autorisations", async ({
  page,
}) => {
  await ouvrir(page, "?accueil&micro=refuse");
  await expect(
    page.getByRole("heading", { level: 1, name: "Autoriser le micro" }),
  ).toBeVisible();
  await expect(page.getByRole("button", { name: "Continuer" })).toBeDisabled();
  await expect(
    page.getByRole("button", { name: "Ouvrir les réglages" }),
  ).toBeEnabled();
  await page.screenshot({ path: `${DOSSIER}/accueil-permissions.png` });
  await verifierDA(page, "[data-accueil]", "never");
});

test("accueil : tout au clavier, le focus est visible", async ({ page }) => {
  await ouvrir(page);
  await page.keyboard.press("Tab");
  const focus = await page.evaluate(() => {
    const el = document.activeElement as HTMLElement | null;
    return el
      ? getComputedStyle(el).outlineStyle !== "none" ||
          getComputedStyle(el).boxShadow !== "none"
      : false;
  });
  expect(focus).toBe(true);
});
