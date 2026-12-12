import { expect, test } from "@playwright/test";
import { verifierDA, DOSSIER } from "./da-f4";
import { allerA, commandesSansFixture, ouvrirCoquille } from "./outils";

// Models screen (Mac: ModeleTexte.swift, MoteurLocal.swift, Locuteurs.swift).

test("modèles : état initial et règles de la DA", async ({ page }) => {
  const erreurs: string[] = [];
  page.on("console", (m) => m.type() === "error" && erreurs.push(m.text()));
  await ouvrirCoquille(page);
  await allerA(page, "Modèles");
  await page.screenshot({ path: `${DOSSIER}/modeles.png` });
  await page.screenshot({
    path: `${DOSSIER}/modeles-entier.png`,
    fullPage: true,
  });
  await verifierDA(page, "main");
  expect(erreurs).toEqual([]);
});

test("modèles : un modèle anglais seul n'est pas recommandé quand la langue est le français", async ({
  page,
}) => {
  await ouvrirCoquille(page);
  await allerA(page, "Modèles");
  await page.getByRole("button", { name: /^Afficher les \d+ autres/ }).click();
  await expect(page.getByText("Parakeet Unified English 0.6B")).toBeVisible();
  await expect(page.getByText(/Recommandé/)).toHaveCount(1);
});

test("modèles : téléchargement d'un modèle de transcription, de la progression à la fin", async ({
  page,
}) => {
  await ouvrirCoquille(page);
  await allerA(page, "Modèles");
  await page.getByRole("button", { name: /^Télécharger \(300 Mo\)/ }).click();
  await page.evaluate(() =>
    window.klythiMock?.emit("model-download-progress", {
      model_id: "canary-180m-flash",
      downloaded: 120_000_000,
      total: 300_000_000,
      percentage: 40,
      bytes_per_sec: 4_000_000,
    }),
  );
  await expect(
    page.getByRole("progressbar", { name: /Canary 180M Flash/ }),
  ).toHaveAttribute("aria-valuenow", "40");
  await expect(
    page.getByRole("button", { name: "Annuler" }).first(),
  ).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/modeles-telechargement.png` });
  await page.evaluate(() =>
    window.klythiMock?.emit("model-download-complete", "canary-180m-flash"),
  );
  await expect(page.getByRole("button", { name: "Utiliser" })).toHaveCount(1);
  expect(await commandesSansFixture(page)).toEqual([]);
});

test("modèles : modèle de texte, progression et serveur", async ({ page }) => {
  await ouvrirCoquille(page);
  await allerA(page, "Modèles");
  await page
    .getByRole("button", { name: /^Télécharger \(1,1 Go\)/ })
    .first()
    .isVisible()
    .catch(() => undefined);
  await page
    .getByRole("combobox", { name: "Modèle", exact: true })
    .selectOption("Qwen3-1.7B-Q4_K_M.gguf");
  await page.getByRole("button", { name: /^Télécharger \(1,1 Go\)/ }).click();
  await page.evaluate(() =>
    window.klythiMock?.emit("model-download", {
      family: "text",
      model_id: "Qwen3-1.7B-Q4_K_M.gguf",
      status: {
        state: "downloading",
        downloaded_bytes: 440_000_000,
        total_bytes: 1_100_000_000,
      },
    }),
  );
  await expect(
    page.getByRole("progressbar", { name: /Qwen3/ }),
  ).toHaveAttribute("aria-valuenow", "40");
  await page.evaluate(() =>
    window.klythiMock?.emit("text-server-state", {
      state: "running",
      model: "Qwen3 1,7B",
    }),
  );
  await expect(page.getByText("En marche")).toBeVisible();
  await page.screenshot({
    path: `${DOSSIER}/modeles-texte-telechargement.png`,
    fullPage: true,
  });
  await page.getByRole("button", { name: "Essayer" }).click();
  await expect(page.getByText(/Bonjour\. \(840 ms\)/)).toBeVisible();
  await page.screenshot({
    path: `${DOSSIER}/modeles-texte-essai.png`,
    fullPage: true,
  });
  expect(await commandesSansFixture(page)).toEqual([]);
});

test("modèles : Ollama, adresse distante signalée", async ({ page }) => {
  await ouvrirCoquille(page);
  await allerA(page, "Modèles");
  await page
    .getByRole("combobox", { name: "Modèle de texte" })
    .selectOption("ollama");
  await expect(
    page.getByRole("combobox", { name: "Modèle", exact: true }),
  ).toBeVisible();
  const adresse = page.getByRole("textbox", { name: "Adresse" });
  await adresse.fill("http://serveur.exemple.net:11434");
  await adresse.blur();
  await expect(page.getByText(/n'est pas sur cet ordinateur/)).toBeVisible();
  await page.screenshot({
    path: `${DOSSIER}/modeles-ollama.png`,
    fullPage: true,
  });
  await verifierDA(page, "main");
});

test("modèles : voix des réunions, téléchargement", async ({ page }) => {
  await ouvrirCoquille(page);
  await allerA(page, "Modèles");
  await page.getByRole("button", { name: /^Télécharger \(35,6 Mo\)/ }).click();
  await page.evaluate(() =>
    window.klythiMock?.emit("model-download", {
      family: "voice",
      model_id: "model.onnx",
      status: {
        state: "downloading",
        downloaded_bytes: 3_000_000,
        total_bytes: 5_992_913,
      },
    }),
  );
  await expect(page.getByRole("progressbar", { name: /voix/ })).toBeVisible();
  await page.screenshot({
    path: `${DOSSIER}/modeles-voix-telechargement.png`,
    fullPage: true,
  });
  await page.evaluate(() =>
    window.klythiMock?.emit("model-download", {
      family: "voice",
      model_id: "model.onnx",
      status: { state: "failed", message: "connection reset" },
    }),
  );
  await expect(
    page.getByRole("alert").filter({ hasText: "connection reset" }),
  ).toBeVisible();
  await page.screenshot({
    path: `${DOSSIER}/modeles-voix-echec.png`,
    fullPage: true,
  });
});

test("modèles : une lecture qui échoue est dite, pas avalée", async ({
  page,
}) => {
  await page.goto("/?echec=modeles");
  await page.getByRole("button", { name: "Modèles", exact: true }).click();
  await expect(
    page
      .getByRole("alert")
      .filter({ hasText: "Lecture ou écriture impossible" })
      .first(),
  ).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/modeles-erreur.png` });
});

test("modèles sur le Mac simulé", async ({ page }) => {
  await ouvrirCoquille(page, "macos");
  await allerA(page, "Modèles");
  await page.screenshot({ path: `${DOSSIER}/modeles-macos.png` });
});

test("modèles : sur le Mac, les modèles de macOS sont proposés", async ({
  page,
}) => {
  await ouvrirCoquille(page, "macos");
  await allerA(page, "Modèles");
  const ligne = page
    .getByText("Reconnaissance vocale de macOS", { exact: true })
    .locator("xpath=ancestor::*[.//button][1]");
  await expect(ligne).toBeVisible();
  await expect(ligne.getByText(/Intégrée à macOS/)).toBeVisible();
  await expect(ligne.getByRole("button", { name: "Utiliser" })).toBeVisible();
  await expect(ligne.getByRole("button", { name: "Supprimer" })).toHaveCount(0);

  await page
    .getByRole("combobox", { name: "Modèle de texte" })
    .selectOption("apple");
  await expect(
    page.getByText(/Le modèle d'Apple, intégré à macOS 26/),
  ).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/modeles-macos.png` });
  await page
    .getByRole("combobox", { name: "Modèle de texte" })
    .scrollIntoViewIfNeeded();
  await page.screenshot({ path: `${DOSSIER}/modeles-macos-apple.png` });
  await verifierDA(page, "main");
  expect(await commandesSansFixture(page)).toEqual([]);
});

test("modèles : sous Windows, rien de macOS", async ({ page }) => {
  await ouvrirCoquille(page);
  await allerA(page, "Modèles");
  await expect(page.getByText("Reconnaissance vocale de macOS")).toHaveCount(0);
  await expect(
    page
      .getByRole("combobox", { name: "Modèle de texte" })
      .locator("option[value=apple]"),
  ).toHaveCount(0);
});
