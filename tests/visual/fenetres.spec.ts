import { expect, test, type Page } from "@playwright/test";
import {
  alignementPastille,
  aPlat,
  barresAllumees,
  CLOCHE,
  hauteurBarre,
  horloge,
  libelleRaccourci,
  mots,
  phraseErreur,
  pourcentPreparation,
  pousser,
  scinder,
  trierCarnet,
} from "../../src/fenetres/regles";
import { commandesSansFixture } from "./outils";

// The four small windows at their real size, in each of their states, on the
// simulated backend; their other states arrive as events, as Rust sends them.
// Captures: test-results/captures/fenetre-<window>-<state>.png.
const DOSSIER = "test-results/captures";

/** Window sizes: HUD bubble plus its 16 px shadow margin, the Mac's others. */
const TAILLES = {
  hud: { width: 392 + 32, height: 260 },
  pastille: { width: 560, height: 42 },
  carnet: { width: 380, height: 460 },
  panneau: { width: 308, height: 640 },
};

const emettre = (page: Page, evenement: string, charge: unknown) =>
  page.evaluate(([e, c]) => window.murmurMock?.emit(e as string, c), [
    evenement,
    charge,
  ] as const);

const ouvrir = async (page: Page, fenetre: keyof typeof TAILLES) => {
  await page.setViewportSize(TAILLES[fenetre]);
  await page.goto(
    fenetre === "hud" ? "/src/overlay/index.html" : `/?fenetre=${fenetre}`,
  );
  await expect(page.locator(`[data-fenetre="${fenetre}"]`)).toBeVisible();
  await page.waitForLoadState("networkidle");
};

/**
 * Elements of the page drawn in amber (text, fill, background, edge): the
 * art direction keeps amber to listening and recording.
 */
const ambres = (page: Page) =>
  page.evaluate(() => {
    const sonde = document.createElement("i");
    sonde.style.setProperty("transition", "none", "important");
    sonde.style.color = "var(--color-ambre-repli)";
    document.body.append(sonde);
    const ambre = getComputedStyle(sonde)
      .color.match(/\d+/g)
      ?.slice(0, 3)
      .join(",");
    sonde.remove();
    const trouves: string[] = [];
    for (const el of Array.from(document.querySelectorAll("body *"))) {
      const s = getComputedStyle(el);
      for (const p of [
        "color",
        "background-color",
        "border-top-color",
        "fill",
      ]) {
        if (
          p === "color" &&
          !el.textContent?.trim() &&
          !(el instanceof SVGElement)
        )
          continue;
        if (p === "border-top-color" && s.borderTopWidth === "0px") continue;
        const v = s.getPropertyValue(p).match(/[\d.]+/g);
        if (!v || v.slice(0, 3).join(",") !== ambre) continue;
        if (v[3] !== undefined && Number(v[3]) === 0) continue;
        trouves.push(`${el.tagName.toLowerCase()} ${p}`);
      }
    }
    return trouves;
  });

/** Any computed color that reads as red. */
const rouges = (page: Page) =>
  page.evaluate(() => {
    const trouves: string[] = [];
    for (const el of Array.from(document.querySelectorAll("*"))) {
      const s = getComputedStyle(el);
      for (const p of [
        "color",
        "background-color",
        "border-top-color",
        "fill",
        "stroke",
      ]) {
        const m = s
          .getPropertyValue(p)
          .match(/rgba?\((\d+), (\d+), (\d+)(?:, ([\d.]+))?\)/);
        if (!m) continue;
        const [r, g, b, a] = [
          +m[1],
          +m[2],
          +m[3],
          m[4] === undefined ? 1 : +m[4],
        ];
        if (a > 0 && r > 150 && r - Math.max(g, b) > 80)
          trouves.push(`${el.tagName} ${p}`);
      }
    }
    return trouves;
  });

const capturer = async (page: Page, nom: string, ambreAttendu: boolean) => {
  await page.waitForTimeout(150);
  await page.screenshot({ path: `${DOSSIER}/fenetre-${nom}.png` });
  expect(await rouges(page)).toEqual([]);
  const ambre = await ambres(page);
  if (ambreAttendu) expect(ambre.length).toBeGreaterThan(0);
  else expect(ambre).toEqual([]);
};

// ---------------------------------------------------------------- rules

test("règles : horloge, message en deux temps, mots", () => {
  expect(horloge(0)).toBe("0:00");
  expect(horloge(12.4)).toBe("0:12");
  expect(horloge(767)).toBe("12:47");
  expect(horloge(5592)).toBe("1:33:12");
  expect(horloge(-3)).toBe("0:00");
  expect(scinder("Micro perdu. Rebranchez-le puis réessayez.")).toEqual({
    titre: "Micro perdu.",
    detail: "Rebranchez-le puis réessayez.",
  });
  expect(scinder("Sans détail")).toEqual({ titre: "Sans détail", detail: "" });
  expect(mots("  un  deux\ntrois ")).toBe(3);
  expect(mots("")).toBe(0);
});

test("règles : jauge de 22 barres en cloche", () => {
  expect(CLOCHE).toHaveLength(22);
  const vide = CLOCHE.map(() => 0);
  const apres = pousser(vide, 0.8);
  expect(apres).toHaveLength(22);
  expect(apres[21]).toBe(0.8);
  expect(pousser(apres, 2)[20]).toBe(0.8);
  expect(pousser(apres, 2)[21]).toBe(1);
  expect(pousser([], 0.5)).toEqual(CLOCHE.map(() => 0.5));
  expect(hauteurBarre(12.3, 0.5)).toBeCloseTo(12.3 * 0.58);
  expect(hauteurBarre(3, 0)).toBe(2);
  expect(hauteurBarre(12.3, 1)).toBeCloseTo(12.3);
  expect(barresAllumees(0.5)).toBe(11);
  expect(barresAllumees(3)).toBe(22);
});

test("règles : carnet dans l'ordre du temps, repère d'abord", () => {
  const lignes = trierCarnet([
    { id: 1, position_ms: 65_000, text: "Budget" },
    { id: 2, position_ms: 5_000, text: "Tour de table" },
    { id: 3, position_ms: 65_000, text: null },
    { id: 4, position_ms: 30_000, text: null },
  ]);
  expect(lignes.map((l) => l.id)).toEqual([2, 4, 3, 1]);
});

test("règles : pastille, panneau, raccourcis", () => {
  expect(
    pourcentPreparation({ state: "transcribing", track: "Moi", percent: 41.6 }),
  ).toBe(42);
  expect(
    pourcentPreparation({ state: "summarizing", step: 1, total: 3 }),
  ).toBeNull();
  expect(alignementPastille("top_left")).toBe("debut");
  expect(alignementPastille("bottom_right")).toBe("fin");
  expect(alignementPastille("auto")).toBe("centre");
  expect(aPlat("deux\nlignes ")).toBe("deux lignes");
  expect(phraseErreur("Modèle absent (/tmp/x). Téléchargez-le.")).toBe(
    "Modèle absent.",
  );
  expect(phraseErreur("a".repeat(200))).toHaveLength(160);
  expect(libelleRaccourci("alt+m", true)).toBe("⌥M");
  expect(libelleRaccourci("ctrl+alt+m", false)).toBe("Ctrl+Alt+M");
  expect(libelleRaccourci("shift+space", false)).toBe("Maj+Espace");
  expect(libelleRaccourci(null, false)).toBeNull();
});

// ---------------------------------------------------------------- HUD

const idMode = (n: number) => `0000000${n}-0000-4000-8000-000000000000`;

const hud = (phase: unknown, extra: Record<string, unknown> = {}) => ({
  phase,
  mode_name: "Message",
  mode_id: idMode(2),
  preview: null,
  mode_list: false,
  listening_since_ms: null,
  audio_ms: null,
  ...extra,
});

test.describe("HUD", () => {
  test("écoute, jauge fixe sous mouvement réduit", async ({ page }) => {
    await ouvrir(page, "hud");
    await emettre(page, "hud-level", { level: 0.6 });
    await expect(
      page.getByRole("meter", { name: "Niveau du micro" }),
    ).toHaveAttribute("aria-valuenow", "60");
    await expect(page.getByText("Message", { exact: true })).toBeVisible();
    await expect(page.getByText("0:12")).toBeVisible();
    await capturer(page, "hud-ecoute", true);
    expect(await commandesSansFixture(page)).toEqual([]);
  });

  test("liste des modes, effacée après 2 s", async ({ page }) => {
    await ouvrir(page, "hud");
    await emettre(
      page,
      "hud-state",
      hud(
        { state: "listening", locked: false },
        {
          mode_name: "Courriel",
          mode_id: idMode(3),
          mode_list: true,
          listening_since_ms: Date.now() - 4000,
        },
      ),
    );
    await expect(page.getByText("Changer de mode")).toBeVisible();
    await expect(page.locator("[aria-current]")).toContainText("Courriel");
    await expect(
      page.getByText("mode suivant, relâchez Ctrl+Espace pour garder"),
    ).toBeVisible();
    await capturer(page, "hud-modes", true);
    await expect(page.getByText("Changer de mode")).toBeHidden({
      timeout: 3000,
    });
  });

  test("liste des modes : le mode brut, sans nom affiché, marqué par son id", async ({
    page,
  }) => {
    await ouvrir(page, "hud");
    await emettre(
      page,
      "hud-state",
      hud(
        { state: "listening", locked: false },
        { mode_name: null, mode_id: idMode(1), mode_list: true },
      ),
    );
    await expect(page.locator("[aria-current]")).toContainText("Voix brute");
  });

  test("aperçu, transcription, mise en forme, erreur", async ({ page }) => {
    await ouvrir(page, "hud");
    await emettre(
      page,
      "hud-state",
      hud(
        { state: "listening", locked: false },
        {
          preview:
            "Bonjour à toutes et à tous, je propose de commencer par le point sur le calendrier puis de passer au budget de la rentrée",
          listening_since_ms: Date.now(),
        },
      ),
    );
    await expect(page.locator('[data-hud="apercu"]')).toBeVisible();
    await expect(page.getByText("Collé")).toBeVisible();
    await capturer(page, "hud-apercu", false);

    await emettre(
      page,
      "hud-state",
      hud({ state: "transcribing" }, { audio_ms: 12_000 }),
    );
    await expect(page.getByText("Transcription…")).toBeVisible();
    await expect(page.getByText("0:12 de son")).toBeVisible();
    await capturer(page, "hud-transcription", false);

    await emettre(
      page,
      "hud-state",
      hud({ state: "formatting" }, { audio_ms: 12_000 }),
    );
    await expect(page.getByText("Message…")).toBeVisible();
    await expect(page.getByRole("progressbar")).toBeVisible();
    await capturer(page, "hud-mise-en-forme", false);

    await emettre(
      page,
      "hud-state",
      hud(
        {
          state: "error",
          message: "Micro perdu. Rebranchez-le puis réessayez.",
        },
        { mode_name: null },
      ),
    );
    await expect(page.getByText("Micro perdu.", { exact: true })).toBeVisible();
    await expect(page.getByText("Rebranchez-le puis réessayez.")).toBeVisible();
    await capturer(page, "hud-erreur", false);

    await emettre(
      page,
      "hud-state",
      hud({ state: "hidden" }, { mode_name: null }),
    );
    await expect(page.locator('[data-fenetre="hud"]')).toBeHidden();
  });

  test.describe("mouvement permis", () => {
    test.use({ reducedMotion: "no-preference" });
    test("l'onde traverse la jauge", async ({ page }) => {
      await ouvrir(page, "hud");
      for (const level of [0.2, 0.9, 0.5, 1, 0.3])
        await emettre(page, "hud-level", { level });
      await page.waitForTimeout(800);
      await capturer(page, "hud-onde", true);
    });
  });
});

// ---------------------------------------------------------------- pastille

const pastille = (shape: unknown, extra: Record<string, unknown> = {}) => ({
  shape,
  elapsed_secs: 767,
  mic_level: 0.42,
  others_level: 0.7,
  notebook_open: false,
  collapsed: false,
  ...extra,
});

const FORMES: {
  nom: string;
  shape: unknown;
  extra?: Record<string, unknown>;
  texte: string;
  ambre: boolean;
}[] = [
  {
    nom: "enregistre",
    shape: { shape: "recording" },
    texte: "12:47",
    ambre: true,
  },
  {
    nom: "depart",
    shape: { shape: "starting" },
    extra: { elapsed_secs: 3 },
    texte: "Prévenez les participants",
    ambre: true,
  },
  { nom: "pause", shape: { shape: "paused" }, texte: "En pause", ambre: false },
  {
    nom: "repere",
    shape: { shape: "marker", position: "12:47" },
    texte: "Repère à 12:47",
    ambre: true,
  },
  {
    nom: "muette",
    shape: { shape: "silent", track: "Autres" },
    texte: "Autres : aucun son reçu",
    ambre: true,
  },
  {
    nom: "fin",
    shape: { shape: "ending", app_name: "Visio", seconds_left: 42 },
    texte: "arrêt dans 42 s",
    ambre: true,
  },
  {
    nom: "repliee",
    shape: { shape: "recording" },
    extra: { collapsed: true },
    texte: "12:47",
    ambre: true,
  },
  {
    nom: "proposee",
    shape: { shape: "proposed", app: { id: "visio.exe", name: "Visio" } },
    texte: "Visio utilise le micro",
    ambre: false,
  },
  {
    nom: "preparation",
    shape: {
      shape: "preparing",
      step: { state: "transcribing", track: "Moi", percent: 42 },
    },
    texte: "Transcription 42 %",
    ambre: false,
  },
  {
    nom: "compte-rendu",
    shape: {
      shape: "preparing",
      step: { state: "summarizing", step: 1, total: 3 },
    },
    texte: "Compte rendu…",
    ambre: false,
  },
  {
    nom: "pret",
    shape: {
      shape: "ready",
      meeting_id: "2026-11-26-point-hebdo",
      title: "Point hebdomadaire",
    },
    texte: "Point hebdomadaire",
    ambre: false,
  },
  {
    nom: "a-transcrire",
    shape: { shape: "to_transcribe", job_id: "2026-11-26_10-00-00" },
    texte: "Enregistrement fini",
    ambre: false,
  },
  {
    nom: "echec",
    shape: {
      shape: "failed",
      message: "La transcription a échoué.",
      openable: true,
    },
    texte: "La transcription a échoué.",
    ambre: false,
  },
];

test.describe("pastille", () => {
  for (const { nom, shape, extra, texte, ambre } of FORMES) {
    test(`forme ${nom}`, async ({ page }) => {
      await ouvrir(page, "pastille");
      await emettre(page, "pastille-state", pastille(shape, extra));
      await expect(page.locator('[data-fenetre="pastille"]')).toContainText(
        texte,
      );
      const largeur = await page
        .locator('[data-fenetre="pastille"]')
        .evaluate((e) => e.getBoundingClientRect().width);
      expect(largeur).toBeLessThanOrEqual(560);
      await capturer(page, `pastille-${nom}`, ambre);
    });
  }

  test("commandes pendant l'enregistrement, au clavier", async ({ page }) => {
    await ouvrir(page, "pastille");
    for (const nom of [
      "Poser un repère",
      "Ouvrir le carnet",
      "Pause",
      "Arrêter",
    ]) {
      await expect(page.getByRole("button", { name: nom })).toBeVisible();
    }
    await page.keyboard.press("Tab");
    await expect(
      page.getByRole("button", { name: "Poser un repère" }),
    ).toBeFocused();
    await emettre(page, "pastille-state", pastille({ shape: "paused" }));
    await expect(
      page.getByRole("button", { name: "Poser un repère" }),
    ).toBeDisabled();
    await expect(page.getByRole("button", { name: "Reprendre" })).toBeVisible();
    expect(await commandesSansFixture(page)).toEqual([]);
  });

  test("un échec de commande se dit sur la pastille", async ({ page }) => {
    await ouvrir(page, "pastille");
    await emettre(
      page,
      "pastille-state",
      pastille({ shape: "proposed", app: { id: "visio.exe", name: "Visio" } }),
    );
    await page.getByRole("button", { name: "Jamais" }).click();
    await expect(
      page.getByText("Pas encore disponible dans cette version."),
    ).toBeVisible();
    await capturer(page, "pastille-erreur", false);
    await page.getByRole("button", { name: "Fermer l'alerte" }).click();
    await expect(page.getByText("Visio utilise le micro")).toBeVisible();
  });
});

// ---------------------------------------------------------------- carnet

test.describe("carnet", () => {
  test("notes et repères, Entrée ajoute une ligne horodatée", async ({
    page,
  }) => {
    await ouvrir(page, "carnet");
    const lignes = page
      .getByRole("list", { name: "Notes et repères" })
      .locator("li[data-ligne]");
    await expect(lignes).toHaveCount(3);
    await expect(lignes.nth(1)).toContainText("Repère");
    const champ = page.getByRole("textbox", { name: "Note" });
    await expect(champ).toBeFocused();
    await capturer(page, "carnet-notes", true);

    await champ.press("Enter");
    await expect(lignes).toHaveCount(3);
    await champ.fill("Envoyer le compte rendu aux participants");
    await champ.press("Enter");
    await expect(lignes).toHaveCount(4);
    await expect(lignes.last()).toContainText("12:47");
    await expect(champ).toHaveValue("");
    expect(await commandesSansFixture(page)).toEqual([]);
  });

  test("vide : l'invite", async ({ page }) => {
    await ouvrir(page, "carnet");
    await emettre(page, "notebook-changed", { lines: [] });
    await expect(
      page.getByText("Tapez une note, Entrée la garde"),
    ).toBeVisible();
    await capturer(page, "carnet-vide", false);
  });
});

// ---------------------------------------------------------------- panneau

test.describe("panneau", () => {
  test("au repos, modes et dernière dictée", async ({ page }) => {
    await ouvrir(page, "panneau");
    await emettre(
      page,
      "hud-state",
      hud({ state: "hidden" }, { mode_name: null }),
    );
    await expect(page.getByText("Prêt à dicter en français.")).toBeVisible();
    await expect(page.getByText("Maintenir Ctrl+Espace")).toBeVisible();
    await expect(
      page.getByRole("button", { name: "Voix brute" }),
    ).toHaveAttribute("aria-pressed", "true");
    await expect(page.getByText("Penser à arroser les plantes")).toBeVisible();
    await page
      .locator('[data-fenetre="panneau"]')
      .screenshot({ path: `${DOSSIER}/fenetre-panneau-repos.png` });
    expect(await rouges(page)).toEqual([]);
    expect(await ambres(page)).toEqual([]);
    const hauteur = await page
      .locator('[data-fenetre="panneau"]')
      .evaluate((e) => e.getBoundingClientRect().height);
    console.log(`panneau au repos : ${Math.round(hauteur)} px de haut`);

    await page.getByRole("button", { name: "Copier" }).click();
    await expect(page.getByRole("button", { name: "Copié" })).toBeVisible();
    await page.getByRole("button", { name: "Courriel" }).click();
    await expect(
      page.getByRole("button", { name: "Courriel" }),
    ).toHaveAttribute("aria-pressed", "true");
    expect(await commandesSansFixture(page)).toEqual([]);
  });

  test("réunion en cours, écoute", async ({ page }) => {
    await ouvrir(page, "panneau");
    await emettre(page, "meetings-state", {
      recording: {
        title: "",
        elapsed_secs: 767,
        tracks: [],
        missing: [],
        paused: false,
      },
      jobs: [],
      revision: 2,
    });
    await emettre(
      page,
      "hud-state",
      hud(
        { state: "listening", locked: false },
        { listening_since_ms: Date.now() },
      ),
    );
    await expect(
      page.getByRole("button", { name: /Arrêter l'enregistrement/ }),
    ).toContainText("12:47");
    await expect(page.getByText("Écoute…")).toBeVisible();
    await page
      .locator('[data-fenetre="panneau"]')
      .screenshot({ path: `${DOSSIER}/fenetre-panneau-reunion.png` });
    expect((await ambres(page)).length).toBeGreaterThan(0);
  });

  test("erreur de la dictée", async ({ page }) => {
    await ouvrir(page, "panneau");
    await emettre(
      page,
      "hud-state",
      hud({ state: "error", message: "Micro perdu. Rebranchez-le." }),
    );
    await expect(page.getByText("Micro perdu.", { exact: true })).toBeVisible();
    await page
      .locator('[data-fenetre="panneau"]')
      .screenshot({ path: `${DOSSIER}/fenetre-panneau-erreur.png` });
    expect(await ambres(page)).toEqual([]);
  });

  test("au repos, la ligne suit le moteur de dictée", async ({ page }) => {
    await ouvrir(page, "panneau");
    await emettre(
      page,
      "hud-state",
      hud({ state: "hidden" }, { mode_name: null, mode_id: null }),
    );
    const etats: [unknown, string, string][] = [
      [{ state: "missing" }, "Aucun modèle de transcription.", "missing"],
      [{ state: "loading" }, "Dictée en préparation…", "loading"],
      [{ state: "busy" }, "Transcription en cours…", "busy"],
      [
        { state: "failed", message: "Failed to load the model file" },
        "Le modèle de transcription n'a pas pu se charger.",
        "failed",
      ],
      [{ state: "ready" }, "Prêt à dicter en français.", "ready"],
    ];
    for (const [status, texte, point] of etats) {
      await emettre(page, "engine-state", { status, model_name: null });
      await expect(page.getByText(texte)).toBeVisible();
      await expect(page.locator("[data-point]")).toHaveAttribute(
        "data-point",
        point,
      );
    }
    // While listening, the dictation's own state wins.
    await emettre(page, "engine-state", {
      status: { state: "missing" },
      model_name: null,
    });
    await emettre(
      page,
      "hud-state",
      hud(
        { state: "listening", locked: false },
        { listening_since_ms: Date.now() },
      ),
    );
    await expect(page.getByText("Écoute…")).toBeVisible();
  });
});
