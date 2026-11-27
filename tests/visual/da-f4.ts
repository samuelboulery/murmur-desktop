import { expect, type Page } from "@playwright/test";
import { commandesSansFixture } from "./outils";

// Art direction rules a browser can measure, for the Settings, Models and
// first-launch screens (the rules of regles.spec.ts, kept short).

const PROPRIETES = [
  "color",
  "background-color",
  "border-top-color",
  "outline-color",
  "fill",
  "stroke",
];

/** Any computed color that reads as red under `racine`. */
const rouges = (page: Page, racine: string) =>
  page.evaluate(
    ({ racine, proprietes }) => {
      const trouves: string[] = [];
      for (const base of Array.from(document.querySelectorAll(racine))) {
        for (const el of [base, ...Array.from(base.querySelectorAll("*"))]) {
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
            if (a > 0 && r > 150 && r - Math.max(g, b) > 80)
              trouves.push(`${el.tagName.toLowerCase()} ${p}: ${m[0]}`);
          }
        }
      }
      return trouves;
    },
    { racine, proprietes: PROPRIETES },
  );

/** Visible controls under `racine` smaller than 24 by 24 px. */
const petitesCibles = (page: Page, racine: string) =>
  page.evaluate((racine) => {
    const selecteur =
      'button, a[href], input:not([type="hidden"]), select, textarea, [role="switch"]';
    const trop: string[] = [];
    for (const base of Array.from(document.querySelectorAll(racine))) {
      for (const el of Array.from(
        base.querySelectorAll<HTMLElement>(selecteur),
      )) {
        const r = el.getBoundingClientRect();
        if (r.width === 0 && r.height === 0) continue;
        if (r.width < 24 || r.height < 24)
          trop.push(
            `${el.tagName.toLowerCase()} "${el.getAttribute("aria-label") ?? el.textContent?.trim().slice(0, 30)}" ${Math.round(r.width)}x${Math.round(r.height)}`,
          );
      }
    }
    return trop;
  }, racine);

/** Text under 11 px under `racine`. */
const textePetit = (page: Page, racine: string) =>
  page.evaluate((racine) => {
    const trop: string[] = [];
    for (const base of Array.from(document.querySelectorAll(racine))) {
      for (const el of Array.from(base.querySelectorAll<HTMLElement>("*"))) {
        const direct = Array.from(el.childNodes).some(
          (n) => n.nodeType === 3 && n.textContent?.trim(),
        );
        if (direct && parseFloat(getComputedStyle(el).fontSize) < 11)
          trop.push(
            `${el.tagName.toLowerCase()} ${el.textContent?.trim().slice(0, 30)}`,
          );
      }
    }
    return trop;
  }, racine);

/**
 * The measurable rules on what is on screen now: no red, targets of 24 px,
 * nothing under 11 px, at most one filled button per header, every command
 * answered by a fixture.
 */
export const verifierDA = async (
  page: Page,
  racine: string,
  entete = "[data-entete-page]",
) => {
  expect(await rouges(page, racine), "aucun rouge").toEqual([]);
  expect(await petitesCibles(page, racine), "cibles de moins de 24 px").toEqual(
    [],
  );
  expect(await textePetit(page, racine), "texte sous 11 px").toEqual([]);
  for (const bloc of await page.locator(entete).all())
    expect(
      await bloc.locator('[data-variante="plein"]').count(),
      "un seul bouton plein par en-tête",
    ).toBeLessThanOrEqual(1);
  expect(await commandesSansFixture(page)).toEqual([]);
};

export const DOSSIER = "test-results/captures";
