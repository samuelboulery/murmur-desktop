// Run: node src/ecrans/reunions/liste.test.ts
import assert from "node:assert/strict";
import type { MeetingListItem } from "@/bindings";
import {
  decouperCompteRendu,
  duree,
  estTitre,
  horloge,
  lignesNotes,
  parJour,
  rangVoix,
  segmentAu,
  titreJour,
} from "./liste.ts";

const r = (id: string, started_at: string): MeetingListItem => ({
  id,
  title: id,
  started_at,
  duration_secs: 60,
  has_summary: false,
  actions_left: 0,
});

// Days: latest first, same day together.
const g = parJour([
  r("a", "2026-11-24T10:00:00"),
  r("b", "2026-11-26T09:00:00"),
  r("c", "2026-11-26T15:00:00"),
]);
assert.deepEqual(
  g.map((x) => x.reunions.map((m) => m.id)),
  [["c", "b"], ["a"]],
);
const libelles = { aujourdhui: "Aujourd'hui", hier: "Hier" };
const now = new Date("2026-11-27T12:00:00");
assert.equal(titreJour(g[0].jour, now, "fr", libelles), "Hier");
assert.equal(titreJour(now, now, "fr", libelles), "Aujourd'hui");

// Durations and clock.
assert.equal(duree(0), "1 s");
assert.equal(duree(45), "45 s");
assert.equal(duree(2820), "47 min");
assert.equal(duree(3900), "1 h 05");
assert.equal(horloge(47), "0:47");
assert.equal(horloge(3725), "1:02:05");

// Report: the Actions part is cut out.
const cr =
  "En bref\nTout va bien.\nActions\n- Léa : envoyer\n- Rien\nDécisions\n- Go";
assert.deepEqual(decouperCompteRendu(cr), {
  avant: "En bref\nTout va bien.",
  apres: "Décisions\n- Go",
});
assert.deepEqual(decouperCompteRendu("Texte seul"), {
  avant: "Texte seul",
  apres: "",
});
assert.ok(estTitre("Décisions"));
assert.ok(!estTitre("- une puce"));
assert.ok(!estTitre("Une phrase finie."));

// Notebook lines.
assert.deepEqual(lignesNotes("0:47  appeler\n1:02:05  clore\nlibre"), [
  { ms: 47_000, texte: "appeler" },
  { ms: 3_725_000, texte: "clore" },
  { ms: null, texte: "libre" },
]);
const seg = (start_ms: number) => ({
  speaker: null,
  text: "",
  start_ms,
  end_ms: start_ms + 10,
});
assert.equal(segmentAu([seg(0), seg(5000), seg(9000)], 6000), 1);
assert.equal(segmentAu([seg(1000)], 0), -1);
assert.equal(rangVoix(["Moi", "Léa"], "Léa"), 2);
console.log("liste.test.ts ok");
