import { expect, test, type Page } from "@playwright/test";
import {
  allerA,
  commandesSansFixture,
  ouvrirCoquille,
  ouvrirGalerie,
  RUBRIQUES,
} from "./outils";

// Art direction rules of the Mac app (Theme.swift, recette.md) that a browser
// can measure. The shell is the sidebar, the title strip and the window
// background; the old screens under src/components are only held to "no red".

const PROPRIETES = [
  "color",
  "background-color",
  "border-top-color",
  "border-right-color",
  "border-bottom-color",
  "border-left-color",
  "outline-color",
  "fill",
  "stroke",
] as const;

/**
 * Every --color-* token of tokens.css, as the browser computes it. Plain
 * arrays in the page: the test transpiler mangles iteration over a Set.
 */
const palette = (page: Page) =>
  page.evaluate(() => {
    const noms: string[] = [];
    const parcourir = (liste: CSSRuleList) => {
      for (const regle of Array.from(liste)) {
        if (regle instanceof CSSStyleRule) {
          for (const nom of Array.from(regle.style)) {
            if (nom.startsWith("--color-") && !noms.includes(nom))
              noms.push(nom);
          }
        }
        if ("cssRules" in regle) parcourir((regle as CSSGroupingRule).cssRules);
      }
    };
    for (const feuille of Array.from(document.styleSheets))
      parcourir(feuille.cssRules);
    const sonde = document.createElement("i");
    // Under reduced motion every element transitions for 1ms: the probe must
    // take each color at once.
    sonde.style.setProperty("transition", "none", "important");
    document.body.append(sonde);
    const valeurs = noms.map((nom) => {
      sonde.style.color = `var(${nom})`;
      return getComputedStyle(sonde).color;
    });
    sonde.remove();
    return ["rgba(0, 0, 0, 0)", ...valeurs];
  });

/**
 * Computed colors of every rendered element under `racine`, off the palette.
 * Fill and stroke are judged on SVG shapes only, and a mask's content is a
 * stencil, not a color.
 */
const horsPalette = (page: Page, racine: string, permises: string[]) =>
  page.evaluate(
    ({ racine, permises, proprietes }) => {
      const ecarts: string[] = [];
      const bases = Array.from(document.querySelectorAll(racine));
      for (const base of bases) {
        for (const el of [base, ...Array.from(base.querySelectorAll("*"))]) {
          if (el.closest("mask, script, style, template")) continue;
          const style = getComputedStyle(el);
          for (const p of proprietes) {
            if ((p === "fill" || p === "stroke") && !(el instanceof SVGElement))
              continue;
            const v = style.getPropertyValue(p);
            if (!v || v === "none" || permises.includes(v)) continue;
            // An invisible edge or outline has no color to judge.
            if (
              p.startsWith("border") &&
              style.getPropertyValue(p.replace("color", "width")) === "0px"
            )
              continue;
            if (p === "outline-color" && style.outlineStyle === "none")
              continue;
            const nom = el.getAttribute("class") ?? "";
            const ligne = `${el.tagName.toLowerCase()}.${nom.slice(0, 60)} ${p}: ${v}`;
            if (!ecarts.includes(ligne)) ecarts.push(ligne);
          }
        }
      }
      return ecarts;
    },
    { racine, permises, proprietes: [...PROPRIETES] },
  );

/** Any computed color that reads as red, on the whole page. */
const rouges = (page: Page) =>
  page.evaluate(
    (proprietes) => {
      const trouves: string[] = [];
      // Plain arrays: see `palette`.
      for (const el of Array.from(document.querySelectorAll("*"))) {
        const style = getComputedStyle(el);
        for (const p of proprietes) {
          const m = style
            .getPropertyValue(p)
            .match(/rgba?\((\d+), (\d+), (\d+)(?:, ([\d.]+))?\)/);
          if (!m) continue;
          const [r, g, b, a] = [
            Number(m[1]),
            Number(m[2]),
            Number(m[3]),
            m[4] === undefined ? 1 : Number(m[4]),
          ];
          const ligne = `${el.tagName.toLowerCase()} ${p}: ${m[0]}`;
          if (
            a > 0 &&
            r > 150 &&
            r - Math.max(g, b) > 80 &&
            !trouves.includes(ligne)
          )
            trouves.push(ligne);
        }
      }
      return trouves;
    },
    [...PROPRIETES],
  );

/** Visible controls under `racine` smaller than 24 by 24 px (WCAG 2.5.8). */
const petitesCibles = (page: Page, racine: string) =>
  page.evaluate((racine) => {
    const selecteur =
      'button, a[href], input:not([type="hidden"]), select, textarea, [role="button"], [role="tab"], [role="switch"], [role="menuitem"]';
    const trop: string[] = [];
    for (const base of Array.from(document.querySelectorAll(racine))) {
      for (const el of Array.from(
        base.querySelectorAll<HTMLElement>(selecteur),
      )) {
        const r = el.getBoundingClientRect();
        if (r.width === 0 && r.height === 0) continue;
        if (r.width < 24 || r.height < 24) {
          trop.push(
            `${el.tagName.toLowerCase()} "${el.getAttribute("aria-label") ?? el.textContent?.trim().slice(0, 30)}" ${Math.round(r.width)}x${Math.round(r.height)}`,
          );
        }
      }
    }
    return trop;
  }, racine);

const COQUILLE = "[data-coquille]";

/** At most one filled (blue) button in each page header. */
const unSeulPleinParEntete = async (page: Page) => {
  const entetes = await page.locator("[data-entete-page]").all();
  expect(entetes.length, "au moins un en-tête de page").toBeGreaterThan(0);
  for (const entete of entetes) {
    expect(
      await entete.locator('[data-variante="plein"]').count(),
      "un seul bouton plein par en-tête",
    ).toBeLessThanOrEqual(1);
  }
};

test.describe("coquille", () => {
  for (const { id, nom } of RUBRIQUES) {
    test(`${id} : règles de la DA`, async ({ page }) => {
      await ouvrirCoquille(page);
      await allerA(page, nom);

      await unSeulPleinParEntete(page);
      expect(
        await horsPalette(page, COQUILLE, await palette(page)),
        "couleurs hors palette dans la coquille",
      ).toEqual([]);
      expect(await rouges(page), "aucun rouge").toEqual([]);
      expect(
        await petitesCibles(page, COQUILLE),
        "cibles de moins de 24 px dans la coquille",
      ).toEqual([]);
      expect(await commandesSansFixture(page)).toEqual([]);
    });
  }
});

test("galerie : règles de la DA", async ({ page }) => {
  await ouvrirGalerie(page);
  await unSeulPleinParEntete(page);
  expect(
    await horsPalette(page, "body", await palette(page)),
    "couleurs hors palette",
  ).toEqual([]);
  expect(await rouges(page), "aucun rouge").toEqual([]);
  expect(await petitesCibles(page, "main"), "cibles de moins de 24 px").toEqual(
    [],
  );
});
