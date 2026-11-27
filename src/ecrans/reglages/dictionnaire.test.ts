import assert from "node:assert/strict";
import {
  fusionner,
  lireRemplacements,
  PONCTUATION_FR,
  termesVocabulaire,
} from "./dictionnaire.ts";

assert.deepEqual(termesVocabulaire('Alpha, "beta";\nALPHA\n\n gamma '), [
  "Alpha",
  "beta",
  "gamma",
]);

assert.deepEqual(
  lireRemplacements('de,vers\nfoo,Foo\n\n"a, b";"x ""y"""\n', "d.csv"),
  [
    { from: "foo", to: "Foo" },
    { from: "a, b", to: 'x "y"' },
  ],
);
assert.deepEqual(lireRemplacements("elise\tÉlyse", "d.txt"), [
  { from: "elise", to: "Élyse" },
]);
assert.deepEqual(
  lireRemplacements('[{"de":"a","vers":"b"},{"from":"c","to":"d"}]', "d.json"),
  [
    { from: "a", to: "b" },
    { from: "c", to: "d" },
  ],
);
assert.throws(() => lireRemplacements("{pas du json", "d.json"), /json/);
assert.throws(() => lireRemplacements("\n\n", "d.csv"), /vide/);

const { regles, ecartees } = fusionner(
  [{ from: "Élise", to: "Élyse" }],
  [
    { from: "elise", to: "x" },
    { from: "bob", to: "Bob" },
  ],
);
assert.equal(ecartees, 1);
assert.equal(regles.length, 2);
assert.ok(PONCTUATION_FR.every((r) => r.from && r.to));
console.log("dictionnaire ok");
