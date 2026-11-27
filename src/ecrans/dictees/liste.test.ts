// Run: node src/ecrans/dictees/liste.test.ts
import assert from "node:assert/strict";
import type { Dictation } from "@/bindings";
import {
  appliquer,
  ilYa,
  joursRestants,
  mesures,
  motsDe,
  parJour,
  retirer,
  titreJour,
  type Liste,
} from "./liste.ts";

const dictee = (
  id: number,
  timestamp: number,
  deleted_at: number | null = null,
): Dictation => ({
  id,
  text: `texte ${id}`,
  raw_text: null,
  timestamp,
  app_name: null,
  app_id: null,
  mode_name: null,
  language: "fr",
  audio_ms: null,
  audio_file: null,
  deleted_at,
});
const liste = (...entries: Dictation[]): Liste => ({
  entries,
  total: entries.length,
  next: null,
});
const vue = { trashed: false, search: "" };
const ids = (l: Liste) => l.entries.map((e) => e.id);

// added: at its place by date, counted once
let r = appliquer(
  liste(dictee(2, 200), dictee(1, 100)),
  { change: "added", entry: dictee(3, 300) },
  vue,
);
assert.deepEqual(ids(r.liste), [3, 2, 1]);
assert.equal(r.liste.total, 3);
r = appliquer(r.liste, { change: "added", entry: dictee(3, 300) }, vue);
assert.equal(r.liste.total, 3, "same event twice");

// added under a search: Rust decides
assert.equal(
  appliquer(
    liste(),
    { change: "added", entry: dictee(1, 1) },
    { trashed: false, search: "x" },
  ).refetch,
  true,
);

// updated: moved to the trash leaves the list, enters the trash view
const aLaCorbeille = dictee(2, 200, 999);
assert.deepEqual(
  ids(
    appliquer(
      liste(dictee(2, 200), dictee(1, 100)),
      { change: "updated", entry: aLaCorbeille },
      vue,
    ).liste,
  ),
  [1],
);
const corbeille = appliquer(
  liste(dictee(5, 1, 500)),
  { change: "updated", entry: aLaCorbeille },
  { trashed: true, search: "" },
);
assert.deepEqual(ids(corbeille.liste), [2, 5], "trash sorted by deletion");

// updated in place
assert.equal(
  appliquer(
    liste(dictee(1, 100)),
    { change: "updated", entry: { ...dictee(1, 100), text: "autre" } },
    vue,
  ).liste.entries[0].text,
  "autre",
);

// purged and reset
assert.deepEqual(
  ids(
    appliquer(
      liste(dictee(1, 1), dictee(2, 2)),
      { change: "purged", id: 1 },
      vue,
    ).liste,
  ),
  [2],
);
assert.equal(appliquer(liste(), { change: "reset" }, vue).refetch, true);
assert.equal(retirer(liste(dictee(1, 1)), 9).total, 1);

// days: local calendar day, today, yesterday, older
const midi = (jour: number) => new Date(2026, 10, jour, 12).getTime() / 1000;
const groupes = parJour([
  dictee(1, midi(27)),
  dictee(2, midi(27) - 60),
  dictee(3, midi(26)),
  dictee(4, midi(3)),
]);
assert.deepEqual(
  groupes.map((g) => g.entries.length),
  [2, 1, 1],
);
const maintenant = new Date(2026, 10, 27, 15);
const lib = { aujourdhui: "Aujourd'hui", hier: "Hier" };
assert.equal(titreJour(groupes[0].jour, maintenant, "fr", lib), "Aujourd'hui");
assert.equal(titreJour(groupes[1].jour, maintenant, "fr", lib), "Hier");
assert.equal(
  titreJour(groupes[2].jour, maintenant, "fr", lib),
  "Mardi 3 novembre",
);
assert.match(titreJour(new Date(2025, 10, 3), maintenant, "fr", lib), /2025/);

// measures
assert.equal(motsDe("Penser à arroser, vendredi."), 4);
assert.equal(motsDe(""), 0);
assert.deepEqual(mesures("un deux trois", 6000), {
  mots: 3,
  caracteres: 13,
  secondes: 6,
  debit: 30,
});
assert.deepEqual(mesures("un", 400), {
  mots: 1,
  caracteres: 2,
  secondes: null,
  debit: null,
});
assert.equal(mesures("é", null).caracteres, 1);

// trash countdown
assert.equal(joursRestants(1000, 30, 1000 + 86_400 * 3 + 5), 27);
assert.equal(joursRestants(1000, 30, 1000 + 86_400 * 40), 0);
assert.equal(joursRestants(null, 30, 5), 30);

// relative time
assert.deepEqual(ilYa(240), { valeur: -4, unite: "minute" });
assert.deepEqual(ilYa(30), { valeur: -30, unite: "second" });
assert.deepEqual(ilYa(26 * 3600), { valeur: -1, unite: "day" });

console.log("liste.test.ts ok");
