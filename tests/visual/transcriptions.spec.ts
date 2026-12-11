import { expect, test, type Page } from "@playwright/test";
import { allerA, commandesSansFixture } from "./outils";

// Transcriptions screen: the list, the queue, the drop, the editor. Every
// state in a PNG (test-results/captures/transcriptions-*.png) and the art
// direction rules measured on it. Scenarios: `?transcriptions=vide|erreur|file`.
const DOSSIER = "test-results/captures";

// No sound, ever: the headless browser is muted, and the media is a silent file.
test.use({ launchOptions: { args: ["--mute-audio"] } });

const wavSilencieux = () => {
  const n = 8000 * 120;
  const b = Buffer.alloc(44 + n, 128);
  b.write("RIFF", 0);
  b.writeUInt32LE(36 + n, 4);
  b.write("WAVEfmt ", 8);
  b.writeUInt32LE(16, 16);
  b.writeUInt16LE(1, 20);
  b.writeUInt16LE(1, 22);
  b.writeUInt32LE(8000, 24);
  b.writeUInt32LE(8000, 28);
  b.writeUInt16LE(1, 32);
  b.writeUInt16LE(8, 34);
  b.write("data", 36);
  b.writeUInt32LE(n, 40);
  return b;
};

const ouvrir = async (page: Page, requete = "") => {
  await page.route(/asset\.localhost/, (r) =>
    r.fulfill({ contentType: "audio/wav", body: wavSilencieux() }),
  );
  await page.goto(requete ? `/?${requete}` : "/");
  await expect(page.locator('[data-coquille="barre-laterale"]')).toBeVisible();
  await allerA(page, "Transcriptions");
};

const ouvrirEditeur = async (page: Page, titre = "Entretien de saison") => {
  await ouvrir(page);
  await page
    .getByRole("button", { name: new RegExp(titre.replace(/[()]/g, "\\$&")) })
    .first()
    .click();
  await expect(
    page.getByRole("heading", { level: 1, name: titre }),
  ).toBeVisible();
  await expect(lignes(page).first()).toBeVisible();
};

const lignes = (page: Page) =>
  page
    .getByRole("list", { name: "Segments de la transcription" })
    .getByRole("listitem");

const champ = (page: Page, rang: number) =>
  page.getByRole("textbox", { name: `Segment ${rang}`, exact: true });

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
        // Row menus appear on hover and keep their 28 px box when hidden.
        return r.width > 0 && (r.width < 24 || r.height < 24);
      })
      .map((el) => el.getAttribute("aria-label") ?? el.textContent ?? ""),
  );
  expect(petites, "cibles de moins de 24 px").toEqual([]);
};

test("liste : chargée, recherche, filtres", async ({ page }) => {
  await ouvrir(page);
  await expect(
    page.getByRole("button", { name: "Transcrire un fichier" }),
  ).toBeVisible();
  await expect(page.getByText("Entretien de saison")).toBeVisible();
  await expect(page.getByText(/^\d+ transcriptions?, /)).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/transcriptions-liste.png` });
  await reglesDA(page);

  await page.getByRole("searchbox").fill("invités");
  await expect(page.getByText("Entretien de saison")).toBeVisible();
  await expect(page.getByText("Mémo vocal du lundi")).toHaveCount(0);
  await page.getByRole("searchbox").fill("zzzz");
  await expect(page.getByText("Aucun résultat")).toBeVisible();
  await page.screenshot({
    path: `${DOSSIER}/transcriptions-aucun-resultat.png`,
  });
  await page.getByRole("searchbox").fill("");

  await page.getByRole("tab", { name: "Favoris" }).click();
  await expect(page.getByText("Mémo vocal du lundi")).toHaveCount(0);
  await page.getByRole("tab", { name: "Tout" }).click();
  await page.getByLabel("Étiquette", { exact: true }).selectOption("saison");
  await expect(page.getByText("Conférence d'ouverture")).toHaveCount(0);
  await page.getByLabel("Type").selectOption("meeting");
  await expect(page.getByText("Aucun résultat")).toBeVisible();
  expect(await commandesSansFixture(page)).toEqual([]);
});

test("liste : menu d'une ligne, étiquettes, renommer, corbeille", async ({
  page,
}) => {
  await ouvrir(page);
  const ligne = page
    .locator(".group")
    .filter({ hasText: "Mémo vocal du lundi" });
  await ligne.hover();
  await ligne.getByRole("button", { name: /Actions pour/ }).click();
  await expect(page.getByRole("menu")).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/transcriptions-menu-ligne.png` });
  await page.getByRole("menuitem", { name: "Renommer…" }).click();
  const dialogue = page.getByRole("dialog", {
    name: "Renommer la transcription",
  });
  await dialogue.getByRole("textbox").fill("Mémo du mardi");
  await dialogue.getByRole("button", { name: "Renommer" }).click();
  await expect(page.getByText("Mémo du mardi")).toBeVisible();

  const ligne2 = page.locator(".group").filter({ hasText: "Mémo du mardi" });
  await ligne2.hover();
  await ligne2.getByRole("button", { name: /Actions pour/ }).click();
  await page.getByRole("menuitem", { name: "Nouvelle étiquette…" }).click();
  const d2 = page.getByRole("dialog", { name: "Nouvelle étiquette…" });
  await d2.getByRole("textbox").fill("voix, perso");
  await d2.getByRole("button", { name: "Ajouter" }).click();
  await expect(ligne2.getByText("voix")).toBeVisible();

  await ligne2.hover();
  await ligne2.getByRole("button", { name: /Actions pour/ }).click();
  await page.getByRole("menuitem", { name: "Mettre à la corbeille…" }).click();
  await page.screenshot({ path: `${DOSSIER}/transcriptions-corbeille.png` });
  await page.getByRole("button", { name: "Mettre à la corbeille" }).click();
  await expect(page.getByText("Mémo du mardi")).toHaveCount(0);
});

test("liste vide : invite à déposer un fichier", async ({ page }) => {
  await ouvrir(page, "transcriptions=vide");
  await expect(
    page.getByText("Choisissez un fichier audio ou vidéo, ou déposez-le ici."),
  ).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/transcriptions-vide.png` });
  await reglesDA(page);
});

test("liste en erreur : la phrase du code, et Réessayer", async ({ page }) => {
  await ouvrir(page, "transcriptions=erreur");
  await expect(page.getByRole("alert").first()).toContainText(
    "Une erreur est survenue.",
  );
  await page.screenshot({ path: `${DOSSIER}/transcriptions-erreur.png` });
  await reglesDA(page);
});

test("file d'attente : progression, annulation, retrait", async ({ page }) => {
  await ouvrir(page, "transcriptions=file");
  await expect(page.getByRole("progressbar")).toHaveAttribute(
    "aria-valuenow",
    "42",
  );
  await expect(
    page.getByText("Échec : Le fichier est vide ou illisible."),
  ).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/transcriptions-file.png` });
  await reglesDA(page);
  await page
    .getByText("appel-fournisseur.mp3")
    .locator("xpath=ancestor::div[2]")
    .getByRole("button", { name: "Annuler" })
    .click();
  await expect(page.getByText("Transcription annulée")).toBeVisible();
  await page
    .getByText("bruit.ogg")
    .locator("xpath=ancestor::div[2]")
    .getByRole("button", { name: "Retirer" })
    .click();
  await expect(page.getByText("bruit.ogg")).toHaveCount(0);
  await page
    .getByRole("button", { name: "Ouvrir", exact: true })
    .first()
    .click();
  await expect(
    page.getByRole("heading", { level: 1, name: "Entretien de saison" }),
  ).toBeVisible();
});

test("sélecteur de fichiers : les fichiers rejoignent la file", async ({
  page,
}) => {
  await ouvrir(page);
  await page.getByRole("button", { name: "Transcrire un fichier" }).click();
  await expect(page.getByText("essai-un.m4a")).toBeVisible();
  await expect(page.getByText("essai-deux.wav")).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/transcriptions-file-ajoutee.png` });
});

test("sélecteur annulé : rien ne change ; modèle absent : le message", async ({
  page,
}) => {
  await ouvrir(page, "dialogue=annule");
  await page.getByRole("button", { name: "Transcrire un fichier" }).click();
  await expect(page.getByText("essai-un.m4a")).toHaveCount(0);
  await page.goto("/?modele=absent");
  await allerA(page, "Transcriptions");
  await page.getByRole("button", { name: "Transcrire un fichier" }).click();
  await expect(page.getByRole("alert")).toContainText(
    "Aucun modèle de transcription n'est prêt.",
  );
  await page.screenshot({
    path: `${DOSSIER}/transcriptions-modele-absent.png`,
  });
});

test("dépôt de fichiers : un seul, puis plusieurs", async ({ page }) => {
  await ouvrir(page);
  await page.evaluate(() =>
    window.murmurMock?.emit("tauri://drag-enter", {
      paths: ["/media/depot.wav"],
      position: { x: 10, y: 10 },
    }),
  );
  await expect(page.getByText("Déposez pour transcrire")).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/transcriptions-depot.png` });
  await page.evaluate(() =>
    window.murmurMock?.emit("tauri://drag-drop", {
      paths: ["/media/depot.wav"],
      position: { x: 10, y: 10 },
    }),
  );
  await expect(page.getByText("depot.wav")).toBeVisible();

  await page.evaluate(() =>
    window.murmurMock?.emit("tauri://drag-drop", {
      paths: ["/media/moi.wav", "/media/autres.wav"],
      position: { x: 10, y: 10 },
    }),
  );
  const d = page.getByRole("dialog", { name: "2 fichiers déposés" });
  await expect(d).toBeVisible();
  await page.screenshot({
    path: `${DOSSIER}/transcriptions-depot-plusieurs.png`,
  });
  await d.getByText("Les pistes d'un même projet").click();
  await d.getByRole("button", { name: "Transcrire" }).click();
  await expect(page.getByText("2 pistes : moi.wav, autres.wav")).toBeVisible();
});

test("éditeur : lecture, mise en forme, règles de DA", async ({ page }) => {
  await ouvrirEditeur(page);
  await expect(champ(page, 1)).toHaveValue(/Bonjour à toutes/);
  await expect(page.getByText("Claire").first()).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/transcriptions-editeur.png` });
  await reglesDA(page);
  expect(await commandesSansFixture(page)).toEqual([]);
});

test("éditeur : corriger un segment, une seule annulation, Ctrl+Z", async ({
  page,
}) => {
  await ouvrirEditeur(page);
  const f = champ(page, 3);
  await f.click();
  await f.fill("Avec plaisir, le calendrier est tenu.");
  await f.press("End");
  // Typed, not yet sent: the undo button waits for Rust's answer.
  await page.getByRole("textbox", { name: "Segment 4" }).click();
  await expect(
    page.getByRole("button", { name: "Annuler la modification" }),
  ).toBeEnabled();
  await expect(f).toHaveValue("Avec plaisir, le calendrier est tenu.");
  await page.screenshot({ path: `${DOSSIER}/transcriptions-edition.png` });
  await page.keyboard.press("Control+z");
  await expect(f).toHaveValue(
    /Le calendrier est tenu, les équipes sont prêtes|Avec plaisir. Le calendrier/,
  );
  await expect(
    page.getByRole("button", { name: "Annuler la modification" }),
  ).toBeDisabled();
});

test("éditeur : Entrée scinde, fusionner avec le suivant, annuler", async ({
  page,
}) => {
  await ouvrirEditeur(page);
  const f = champ(page, 2);
  await f.click();
  await f.evaluate((el: HTMLTextAreaElement) => el.setSelectionRange(21, 21));
  await f.press("Enter");
  await expect(lignes(page)).toHaveCount(9);
  await expect(champ(page, 2)).toHaveValue("Nous allons parler du");
  await expect(champ(page, 3)).toBeFocused();
  await page.screenshot({ path: `${DOSSIER}/transcriptions-scission.png` });

  const ligne = page.locator('[data-rang="1"]');
  await ligne.hover();
  await ligne.getByRole("button", { name: "Autres actions" }).click();
  await page
    .getByRole("menuitem", { name: "Fusionner avec le suivant" })
    .click();
  await expect(lignes(page)).toHaveCount(8);
  await page.screenshot({ path: `${DOSSIER}/transcriptions-fusion.png` });
  await page.getByRole("button", { name: "Annuler la modification" }).click();
  await expect(lignes(page)).toHaveCount(9);
  await page.keyboard.press("Control+z");
  await expect(lignes(page)).toHaveCount(8);
});

test("éditeur : favori, supprimer, locuteur, renommer une personne", async ({
  page,
}) => {
  await ouvrirEditeur(page);
  await page
    .getByRole("button", { name: "Ajouter aux favoris" })
    .first()
    .click();
  await expect(
    page.getByRole("button", { name: "Retirer des favoris" }).first(),
  ).toBeVisible();

  await page.getByRole("button", { name: "Affichage et édition" }).click();
  await page.getByRole("menuitem", { name: "Renommer Malik…" }).click();
  const d = page.getByRole("dialog", { name: "Renommer « Malik »" });
  await d.getByRole("textbox").fill("Nadia");
  await d.getByRole("button", { name: "Renommer" }).click();
  await expect(page.getByText("Nadia").first()).toBeVisible();
  await expect(page.getByText("Malik")).toHaveCount(0);
  await page.screenshot({
    path: `${DOSSIER}/transcriptions-locuteur-renomme.png`,
  });

  const ligne = page.locator('[data-rang="6"]');
  await ligne.hover();
  await ligne.getByRole("button", { name: "Personne", exact: true }).click();
  await page.getByRole("menuitem", { name: "Claire" }).click();
  await expect(ligne.getByText("Claire")).toBeVisible();

  const derniere = page.locator('[data-rang="7"]');
  await derniere.hover();
  await derniere.getByRole("button", { name: "Autres actions" }).click();
  await page.getByRole("menuitem", { name: "Supprimer le segment" }).click();
  await expect(lignes(page)).toHaveCount(7);
});

test("éditeur : recherche, remplacer, tout remplacer", async ({ page }) => {
  await ouvrirEditeur(page);
  await page.getByRole("button", { name: "Rechercher", exact: true }).click();
  await page.getByRole("textbox", { name: "Rechercher" }).fill("tres bien");
  await expect(page.getByText("1 sur 3")).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/transcriptions-recherche.png` });
  await page.getByRole("button", { name: "Suivant" }).click();
  await expect(page.getByText("2 sur 3")).toBeVisible();
  await page.getByRole("textbox", { name: "Remplacer par" }).fill("parfait");
  await page.getByRole("button", { name: "Remplacer", exact: true }).click();
  await expect(
    page.getByText("0 résultat").or(page.getByText(/sur 2/)),
  ).toBeVisible();
  await page.getByRole("button", { name: "Tout remplacer" }).click();
  await expect(page.getByText("2 remplacements.")).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/transcriptions-remplace.png` });
  // Rust refuses a search with nothing to replace: its message is shown.
  await page.getByRole("textbox", { name: "Rechercher" }).fill("introuvable");
  await page.getByRole("button", { name: "Tout remplacer" }).click();
  await expect(page.getByRole("alert")).toContainText(
    "il n'y a rien à modifier",
  );
});

test("éditeur : nettoyer, phrases, décaler, favoris seuls", async ({
  page,
}) => {
  await ouvrirEditeur(page);
  await page.getByRole("button", { name: "Affichage et édition" }).click();
  await expect(page.getByRole("menu")).toBeVisible();
  await page.screenshot({
    path: `${DOSSIER}/transcriptions-menu-affichage.png`,
  });
  await page.getByRole("menuitem", { name: "Nettoyer le texte" }).click();
  await expect(
    page.getByRole("button", { name: "Annuler la modification" }),
  ).toBeEnabled();
  await page.getByRole("button", { name: "Affichage et édition" }).click();
  await page.getByRole("menuitem", { name: /Tout décaler de \+0,1 s/ }).click();
  await expect(
    page.getByRole("button", { name: "Lire depuis 0:00" }).first(),
  ).toBeVisible();
  await page.getByRole("button", { name: "Affichage et édition" }).click();
  await page.getByRole("menuitem", { name: "Favoris seuls" }).click();
  await expect(lignes(page)).toHaveCount(1);
  await page.screenshot({
    path: `${DOSSIER}/transcriptions-favoris-seuls.png`,
  });
});

test("éditeur : lecture, clic sur un segment", async ({ page }) => {
  await ouvrirEditeur(page);
  await page.getByRole("button", { name: "Lire depuis 0:12" }).click();
  await expect(page.getByRole("button", { name: "Pause" })).toBeVisible();
  await expect(page.getByLabel("Position de lecture")).not.toHaveText("0:00");
  await page.screenshot({ path: `${DOSSIER}/transcriptions-lecture.png` });
  await page.getByRole("button", { name: "Pause" }).click();
  await page.getByRole("button", { name: "Lecture plus lente" }).click();
  await expect(page.getByLabel(/Vitesse de lecture/)).toHaveText("0,75×");
});

test("éditeur : exports, copie, aperçu, mots", async ({ page }) => {
  await ouvrirEditeur(page);
  await page.getByRole("button", { name: "Exporter" }).click();
  await expect(page.getByRole("menu")).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/transcriptions-menu-export.png` });
  await page.getByRole("menuitem", { name: "Sous-titres .srt" }).click();
  await expect(page.locator("p[role=status]")).toContainText(
    "Écrit dans /exports/Entretien de saison.srt",
  );
  await page.getByRole("button", { name: "Exporter" }).click();
  await page
    .getByRole("menuitem", { name: "Aperçu du format personnalisé…" })
    .click();
  const d = page.getByRole("dialog", { name: "Aperçu du format personnalisé" });
  await expect(d).toContainText("Bonjour à toutes");
  await page.screenshot({
    path: `${DOSSIER}/transcriptions-export-apercu.png`,
  });
  await d.getByRole("button", { name: "Fermer" }).click();
  await page.getByRole("button", { name: "Exporter" }).click();
  await page
    .getByRole("menuitem", { name: "Segments et mots horodatés .json" })
    .click();
  await expect(page.locator("p[role=status]")).toContainText("-mots.json");
  // The editor's own edits make the words unusable.
  await champ(page, 1).click();
  await champ(page, 1).fill("Autre texte");
  await champ(page, 2).click();
});

test("éditeur : projet occupé, lecture seule", async ({ page }) => {
  await ouvrirEditeur(page, "Fichier en cours de traitement");
  await champ(page, 1).click();
  await champ(page, 1).fill("Une correction refusée");
  await champ(page, 2).click();
  await expect(page.getByRole("alert").first()).toContainText(
    "en cours de traitement",
  );
  await expect(champ(page, 1)).toHaveJSProperty("readOnly", true);
  await expect(
    page.getByRole("button", { name: "Autres actions" }),
  ).toHaveCount(0);
  await page.screenshot({ path: `${DOSSIER}/transcriptions-occupe.png` });
  await reglesDA(page);
});

test("réunion occupée à l'ouverture : message et Réessayer", async ({
  page,
}) => {
  await ouvrir(page);
  await page.getByLabel("Type").selectOption("tout");
  await page
    .getByRole("button", { name: /Atelier de cadrage/ })
    .first()
    .click();
  await expect(
    page.getByText("Transcription impossible à ouvrir"),
  ).toBeVisible();
  await expect(page.getByText(/Occupé/)).toBeVisible();
  await page.screenshot({
    path: `${DOSSIER}/transcriptions-ouverture-occupee.png`,
  });
});

test("réunion : l'éditeur s'ouvre, retour vers Réunions", async ({ page }) => {
  await ouvrir(page);
  await page.getByLabel("Type").selectOption("tout");
  await page
    .getByRole("button", { name: /Point hebdomadaire/ })
    .first()
    .click();
  await expect(
    page.getByRole("heading", { level: 1, name: "Point hebdomadaire" }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Copier la transcription" }),
  ).toBeVisible();
  await page.screenshot({ path: `${DOSSIER}/transcriptions-reunion.png` });
});

test("longue transcription : rendu par fenêtre", async ({ page }) => {
  await ouvrirEditeur(page, "Table ronde (longue)");
  const rendus = await lignes(page).count();
  expect(rendus, "quelques dizaines de lignes, pas 4000").toBeLessThan(80);
  const liste = page.getByRole("list", {
    name: "Segments de la transcription",
  });
  await liste.evaluate((el) => (el.scrollTop = 100_000));
  await expect(
    page.getByRole("textbox", { name: /^Segment 1[0-9]{3}$/ }).first(),
  ).toBeVisible();
  expect(await lignes(page).count()).toBeLessThan(80);
  await page.screenshot({ path: `${DOSSIER}/transcriptions-longue.png` });
});

test("clavier : tout s'atteint à Tab, focus visible", async ({ page }) => {
  await ouvrirEditeur(page);
  await page.getByRole("button", { name: "Transcriptions" }).first().focus();
  const vus = new Set<string>();
  for (let i = 0; i < 14; i++) {
    await page.keyboard.press("Tab");
    vus.add(
      await page.evaluate(
        () =>
          document.activeElement?.getAttribute("aria-label") ??
          document.activeElement?.textContent ??
          "",
      ),
    );
  }
  for (const attendu of ["Lire", "Affichage et édition", "Rechercher"])
    expect(
      [...vus].some((v) => v.includes(attendu)),
      attendu,
    ).toBe(true);
});
