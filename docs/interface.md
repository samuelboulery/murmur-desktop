# Writing a screen

Klythi looks and behaves like the macOS app (`../klythi`, read only). Its art
direction, "Obsidienne organique", lives in `Sources/Klythi/Theme.swift`; this
repo mirrors it in `src/styles/tokens.css` (tokens) and `src/ui/` (primitives).
Dark only. One blue accent. No red.

## Where things go

| Path                                        | What                                                                                 |
| ------------------------------------------- | ------------------------------------------------------------------------------------ |
| `src/app/`                                  | Shell: `Shell`, `BarreLaterale`, `BarreTitre`, `navigation.ts`                       |
| `src/app/ecrans.tsx`                        | Section to screen map. Replace your section's entry with your screen                 |
| `src/ecrans/<rubrique>/`                    | Your screen: `dictees`, `modes`, `transcriptions`, `reunions`, `reglages`, `modeles` |
| `src/fenetres/<fenetre>/`                   | Other windows: `hud`, `pastille`, `carnet`, `panneau`                                |
| `src/i18n/locales/{fr,en}/<namespace>.json` | Your texts, in your section's namespace                                              |
| `src/dev/fixtures/`                         | Simulated backend answers                                                            |

Navigation: `useNavigation()` gives `rubrique`, `element` (the open item, or
null for the list), `aller(rubrique, element?)`, `ouvrir(element)`, `fermer()`.

## Primitives (`import { ... } from "@/ui"`)

Mac names, one file each, no business logic. Every control has a visible
focus ring, works with the keyboard and respects reduced motion.

| Primitive                  | Props                                                                                                                                                                                                                                                                          |
| -------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `Page`                     | `titre, sousTitre?, actions?, retour?, large?, fixe?, pied?, children`. Header + content scrolling at the 720px reading width (`large`: full width; `fixe`: content does not scroll, for a screen whose own list scrolls)                                                      |
| `EntetePage`               | `titre, sousTitre?, actions?, retour?: { libelle, action }, large?`. `actions` holds at most one `Bouton variante="plein"`                                                                                                                                                     |
| `Carte`                    | `marge? = true, className?, children`. Carved surface, radius 16                                                                                                                                                                                                               |
| `Groupe`                   | `titre?, note?, children`. One carved surface for a list of `Rangee`, hairline between rows                                                                                                                                                                                    |
| `Rangee`                   | `libelle, aide?, desactive?, libre?, children` (the control, on the right). A `<label>`: its control takes the label as name. `libre` stacks content under the label. A label with help keeps `--spacing-libelle` (160 px); narrower, the control moves under it, on the right |
| `Legende`                  | `children, id?`. Section caption, spaced capitals                                                                                                                                                                                                                              |
| `Bouton`                   | `variante?: "doux" \| "plein" \| "fantome" \| "icone"`, `icone?`, plus `<button>` props. `icone` variant needs `aria-label`                                                                                                                                                    |
| `ChampRecherche`           | `valeur, onChange, invite?, largeur? = 260`. Escape clears                                                                                                                                                                                                                     |
| `ChampTexte` / `ZoneTexte` | `<input>` / `<textarea>` props + `invalide?`. Give `ChampTexte` a width                                                                                                                                                                                                        |
| `Interrupteur`             | `actif, onChange, ...<button>` props. `role="switch"`, 34x18                                                                                                                                                                                                                   |
| `Selecteur`                | `options: { valeur, libelle }[], valeur, onChange, largeur? = 200`. Native `<select>`                                                                                                                                                                                          |
| `Onglets`                  | `options, valeur, onChange, aria-label`. Arrow keys move; the active tab is lighter, never blue                                                                                                                                                                                |
| `Menu`                     | `titre, elements: { libelle, action, icone?, desactive? }[], icone?, alignement?: "gauche" \| "droite"`. Arrows, Home, End, Escape                                                                                                                                             |
| `Dialogue`                 | `ouvert, titre, texte?, confirmer: { libelle, action, desactive? }, annuler, onFermer, children?`. Native `<dialog>`                                                                                                                                                           |
| `EtatVide`                 | `titre, icone, texte?, actions?`. Centred empty state                                                                                                                                                                                                                          |
| `Bandeau`                  | `message, icone?, actions?`. `role="alert"`: a failed command is shown here, never swallowed                                                                                                                                                                                   |
| `Touche` / `Touches`       | `libelle`. One drawn key / a shortcut split into keys (`"Ctrl+Maj+Espace"`, `"⇧⌘Espace"`)                                                                                                                                                                                      |
| `Roue`                     | `cote? = 14, libelle?`. Waiting, unknown duration                                                                                                                                                                                                                              |
| `BarreDouce`               | `libelle, valeur?` (0 to 1; without it, a `Roue`), `detail?`                                                                                                                                                                                                                   |
| `Icone`                    | `symbole: Symbole, cote? = 16, comete?, className?`. The Mac's drawn icons (`SYMBOLES` lists them); takes the text color. Otherwise use `lucide-react`                                                                                                                         |
| `cx`                       | `cx("a", cond && "b")`: joins class names                                                                                                                                                                                                                                      |

## Tokens

Tailwind 4 utilities generated from `tokens.css`. Tailwind's own palette is
removed: only these exist.

- Colors: `fond-obsidienne`, `surface-taillee`, `accent-obsidienne` (selection,
  progress), `accent-plein` (filled button), `ambre-repli` (listening and
  recording only), `voix-1` to `voix-6` (speaker dots). Ink: `encre-titre`,
  `encre-carte`, `encre-corps`, `encre-second` (13px and up), `encre-faible`,
  `encre-eteinte` (disabled only). Fills: `surface-repos`, `surface-survol`,
  `surface-selection`, `surface-choisie`. Edges: `arete-filet`,
  `arete-controle`, `arete-survol`. Example: `text-encre-second bg-surface-repos`.
- Spacing: `fin` 2, `serre` 4, `demi` 6, `petit` 8, `moyen` 12, `large` 16,
  `page` 24, `bloc` 32, `chapitre` 48; `controle` 28 is the height of every
  control. Numeric utilities walk the same 4px grid (`p-2` = 8px).
- Radii: `rounded-icone` 7, `rounded-controle` 8, `rounded-ligne` 12,
  `rounded-carte` 16.
- Text roles, never a bare size: `text-titre-page` (26 light),
  `text-titre-section` (17 semibold), `text-corps` (13), `text-second` (12),
  `text-legende` (11 medium, spaced), `text-mention` (11). Nothing under 11px.
- Surfaces and motion: `surface-taillee` (carved fill + 1px gradient edge),
  `shadow-flottant`, `mouvement-vif` (press, toggle), `mouvement-doux` (hover,
  appear), `mouvement-ample` (screen change), `focus-contour` (focus ring).

## Art direction rules

- One filled blue button per page header, at most. Everything else is `doux`.
- Tabs are grey, never blue. No red anywhere: an alert reads by its glyph
  (`exclamationmark.triangle`) and its contrast.
- No color outside `tokens.css`: no hex, no `rgb(`, no `bg-white`. Need a new
  one? Add a token named after the Swift.
- Figures stay in the app's font (`tabular-nums`, no monospace).
- Targets are at least 24 by 24 px; controls are 28 high.
- Every text through i18next: `useTranslation("reunions")`, keys in both
  `fr` and `en`. French is the default.

## Simulated backend

`pnpm dev:mock` (port 1477) runs the UI in a browser with `src/dev/mock.ts`
answering Tauri. `?plateforme=macos` simulates the Mac (Windows otherwise),
`?galerie` shows every primitive in every state. A command without a fixture
fails with an error naming it, and `window.klythiMock.missing()` lists them.

To add one, in `src/dev/fixtures/index.ts` (data in the section's file,
invented and neutral, never a real name or a real meeting):

```ts
listMeetings: () => meetings, // typed on @/bindings: the Rust return value
getMeeting: () => { throw "introuvable"; }, // a thrown string is a Rust Err
```

Events: `await window.klythiMock.emit("meetings-state", state)`. Plugin
commands go in `pluginFixtures` by full name (`"plugin:window|close"`).

## Checks

```sh
pnpm check:da            # no hard-coded color, no raw Tailwind color in new code
pnpm check:translations  # same keys in fr and en, per namespace
pnpm test:ui             # headless Playwright: DA rules + captures
```

`pnpm test:ui` starts the mock server itself (`KLYTHI_PORT`, default 1477).
Captures land in `test-results/captures/` at 1040 by 700: `windows-<rubrique>.png`,
`macos-<rubrique>.png`, `galerie*.png`. Look at them next to the Mac app.
Never launch the Tauri app on the Mac.
