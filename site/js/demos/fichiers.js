// Démo « fichiers » : un fichier déposé, transcrit sur l'ordinateur, puis
// exporté. Aucun fichier n'est jamais lu : tout dépôt joue le scénario du
// fichier d'exemple de atelier/COPY.md.

const NB = " ";
const nb = (s) =>
  s
    .replace(/ ([?!:;])/g, `${NB}$1`)
    .replace(/« /g, `«${NB}`)
    .replace(/ »/g, `${NB}»`);

const FICHIER = "conference-compost-collectif.m4a";
const DUREE = "42:18";
const TITRE = "Conférence compost collectif";

const LIGNES = [
  ["00:02", "00:05", "Bonjour à toutes et à tous, merci d'être venus ce soir."],
  ["00:06", "00:11", "On va parler du compost collectif, qui tourne depuis deux ans dans le quartier."],
  ["00:12", "00:17", "Au départ, il y avait trois bacs et une dizaine de foyers."],
  ["00:18", "00:23", "Aujourd'hui, on compte huit bacs et une quarantaine de foyers."],
];

// Extraits exacts (rendu de crates/klythi-core/src/export.rs, via COPY.md).
const EXTRAITS = {
  srt: `1
00:00:02,400 --> 00:00:05,900
Bonjour à toutes et à tous, merci d'être venus ce soir.

2
00:00:06,300 --> 00:00:11,800
On va parler du compost collectif, qui tourne depuis deux ans dans le quartier.

3
00:00:12,200 --> 00:00:17,500
Au départ, il y avait trois bacs et une dizaine de foyers.

4
00:00:18,100 --> 00:00:23,600
Aujourd'hui, on compte huit bacs et une quarantaine de foyers.`,
  md: `[0:00:02] Bonjour à toutes et à tous, merci d'être venus ce soir.

[0:00:06] On va parler du compost collectif, qui tourne depuis deux ans dans le quartier.

[0:00:12] Au départ, il y avait trois bacs et une dizaine de foyers.

[0:00:18] Aujourd'hui, on compte huit bacs et une quarantaine de foyers.`,
  csv: `debut,fin,texte
00:00:02.400,00:00:05.900,"Bonjour à toutes et à tous, merci d'être venus ce soir."
00:00:06.300,00:00:11.800,"On va parler du compost collectif, qui tourne depuis deux ans dans le quartier."
00:00:12.200,00:00:17.500,"Au départ, il y avait trois bacs et une dizaine de foyers."
00:00:18.100,00:00:23.600,"Aujourd'hui, on compte huit bacs et une quarantaine de foyers."`,
};

// Entrées du menu d'export de l'app, dans l'ordre de COPY.md.
const FORMATS = [
  ["txt", "Texte", ".txt"],
  ["md", "Markdown", ".md"],
  ["srt", "Sous-titres", ".srt"],
  ["vtt", "Sous-titres", ".vtt"],
  ["docx", "Word", ".docx"],
  ["json", "Segments", ".json"],
  ["csv", "Tableur", ".csv"],
  ["html", "Page web", ".html"],
  ["perso", "Format personnalisé", ".txt"],
];

const LIVE = {
  depot: "Fichier ajouté à la file d'attente.",
  nonLu: "Votre fichier n'est pas lu : la démo transcrit toujours le fichier d'exemple.",
  enCours: `Transcription de ${FICHIER} sur cet ordinateur.`,
  prete: "Transcription terminée. Le bouton Ouvrir l'affiche.",
  fin: "Transcription terminée, 4 lignes affichées.",
  format: (f) => `Aperçu au format ${f}.`,
  copie: "Transcription copiée.",
};

const TYPE_GLISSE = "application/x-klythi-exemple";

function el(tag, attrs = {}, ...enfants) {
  const n = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === null || v === undefined || v === false) continue;
    if (k === "class") n.className = v;
    else if (k === "text") n.textContent = v;
    else if (k.startsWith("on")) n.addEventListener(k.slice(2), v);
    else n.setAttribute(k, v === true ? "" : v);
  }
  for (const e of enfants.flat()) if (e !== null && e !== undefined && e !== false) n.append(e);
  return n;
}
const svg = (chemin, taille = 16, vb = 16) => {
  const s = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  s.setAttribute("viewBox", `0 0 ${vb} ${vb}`);
  s.setAttribute("width", taille);
  s.setAttribute("height", taille);
  s.setAttribute("aria-hidden", "true");
  s.setAttribute("focusable", "false");
  s.innerHTML = chemin;
  return s;
};
const ICONES = {
  dictees: '<path d="M8 2.5a2 2 0 0 1 2 2v3a2 2 0 0 1-4 0v-3a2 2 0 0 1 2-2Z M4.5 7.5a3.5 3.5 0 0 0 7 0 M8 11v2.5" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>',
  modes: '<path d="M3 4.5h10M3 8h10M3 11.5h10" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/><circle cx="6" cy="4.5" r="1.4" fill="currentColor"/><circle cx="10.5" cy="8" r="1.4" fill="currentColor"/><circle cx="5" cy="11.5" r="1.4" fill="currentColor"/>',
  transcriptions: '<path d="M4 2.5h5l3 3v8H4z M9 2.5v3h3 M6 8.5h4M6 11h4" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/>',
  reunions: '<circle cx="6" cy="6" r="2" fill="none" stroke="currentColor" stroke-width="1.3"/><circle cx="11" cy="6.5" r="1.6" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M2.5 13a3.5 3.5 0 0 1 7 0 M9.5 10.2a3 3 0 0 1 4 2.8" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>',
  reglages: '<circle cx="8" cy="8" r="2.2" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M8 1.8v2M8 12.2v2M1.8 8h2M12.2 8h2M3.6 3.6l1.4 1.4M11 11l1.4 1.4M3.6 12.4 5 11M11 5l1.4-1.4" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>',
  modeles: '<path d="M8 1.8 13.5 5v6L8 14.2 2.5 11V5z M2.5 5 8 8.2 13.5 5 M8 8.2v6" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/>',
  depot: '<path d="M16 4v16 M9.5 13.5 16 20l6.5-6.5 M6 21v4.5A1.5 1.5 0 0 0 7.5 27h17a1.5 1.5 0 0 0 1.5-1.5V21" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>',
  audio: '<path d="M4 2.5h5l3 3v8H4z M9 2.5v3h3" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/><path d="M6.5 8.5v3M8 7.5v5M9.5 9v2" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>',
  coche: '<path d="M3.5 8.5 6.5 11.5 12.5 4.5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>',
  lecture: '<path d="M5 3.5v9l7.5-4.5z" fill="currentColor"/>',
  copier: '<rect x="5.5" y="5.5" width="8" height="8" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M3.5 10.5h-.5a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1h6.5a1 1 0 0 1 1 1v.5" fill="none" stroke="currentColor" stroke-width="1.3"/>',
};

export function mount(root, { reducedMotion = false } = {}) {
  const reduit = !!reducedMotion;
  const nettoyages = [];
  const ecouter = (cible, type, fn, opts) => {
    cible.addEventListener(type, fn, opts);
    nettoyages.push(() => cible.removeEventListener(type, fn, opts));
  };

  /* Horloge unique, en pause hors écran ou onglet caché. */
  let aLEcran = true;
  let ongletVisible = !document.hidden;
  const taches = new Set();
  const attendre = (ms, fn) => {
    const t = { restant: ms, fn };
    taches.add(t);
    return t;
  };
  let dernier = performance.now();
  const horloge = setInterval(() => {
    const maintenant = performance.now();
    const dt = Math.min(maintenant - dernier, 120);
    dernier = maintenant;
    if (!aLEcran || !ongletVisible) return;
    for (const t of [...taches]) {
      if (!taches.has(t)) continue;
      t.restant -= dt;
      if (t.restant <= 0) {
        taches.delete(t);
        t.fn();
      }
    }
  }, 50);

  const live = el("div", { class: "lecteur-seul", "aria-live": "polite", "aria-atomic": "true" });
  let tAnnonce = null;
  const annoncer = (msg) => {
    clearTimeout(tAnnonce);
    live.textContent = "";
    tAnnonce = setTimeout(() => (live.textContent = nb(msg)), 60);
  };
  const rejouer = (n, classe) => {
    if (reduit || !n) return;
    n.classList.remove(classe);
    void n.offsetWidth;
    n.classList.add(classe);
  };

  let etape = "depot"; // depot | file | editeur
  let format = "srt";

  /* --------------------------------------------------------- Fenêtre */
  const laterale = el(
    "div",
    { class: "d-fichiers-laterale", "aria-hidden": "true" },
    [
      ["dictees", "Dictées"],
      ["modes", "Modes"],
      ["transcriptions", "Transcriptions"],
      ["reunions", "Réunions"],
      ["reglages", "Réglages"],
      ["modeles", "Modèles"],
    ].map(([id, l]) =>
      el("span", { class: `d-fichiers-lat${id === "transcriptions" ? " est-active" : ""}` }, svg(ICONES[id]), el("span", { text: l })),
    ),
  );

  /* Dépôt */
  const carteExemple = el(
    "div",
    { class: "d-fichiers-exemple", draggable: "true", "aria-hidden": "true" },
    el("span", { class: "d-fichiers-exemple-icone" }, svg(ICONES.audio, 16)),
    el("span", { class: "d-fichiers-exemple-nom", text: FICHIER }),
    el("span", { class: "d-fichiers-exemple-duree", text: DUREE }),
  );
  const texteZone = el("p", { class: "d-fichiers-zone-texte", text: "Déposez un fichier audio ou vidéo" });
  const boutonTranscrire = el("button", { type: "button", class: "d-fichiers-bouton-app d-fichiers-bouton-app--accent", text: "Transcrire un fichier", onclick: () => deposer({ exemple: true, focus: true }) });
  const zone = el(
    "div",
    { class: "d-fichiers-zone" },
    el("span", { class: "d-fichiers-zone-icone" }, svg(ICONES.depot, 32, 32)),
    texteZone,
    el("p", { class: "d-fichiers-second", text: "Le fichier rejoint la file d'attente des transcriptions." }),
    boutonTranscrire,
  );
  const titreDepot = el("h3", { class: "d-fichiers-titre-page", tabindex: "-1", text: "Transcriptions" });
  const sceneDepot = el(
    "div",
    { class: "d-fichiers-scene d-fichiers-scene--depot" },
    titreDepot,
    el("div", { class: "d-fichiers-exemple-rangee" }, el("span", { class: "d-fichiers-second", "aria-hidden": "true", text: "Fichier d'exemple" }), carteExemple),
    zone,
  );

  /* File d'attente */
  const titreFile = el("h3", { class: "d-fichiers-titre-page", tabindex: "-1", text: "Transcriptions" });
  const etatFile = el("p", { class: "d-fichiers-file-etat" });
  const remplissage = el("span", { class: "d-fichiers-remplissage" });
  const barre = el("span", { class: "d-fichiers-barre", role: "progressbar", "aria-label": "Transcription", "aria-valuemin": "0", "aria-valuemax": "100", "aria-valuenow": "0" }, remplissage);
  const pourcent = el("span", { class: "d-fichiers-pourcent", text: `0${NB}%` });
  const noteNonLu = el("p", { class: "d-fichiers-note", hidden: true, text: nb(LIVE.nonLu) });
  const boutonOuvrir = el("button", { type: "button", class: "d-fichiers-bouton-app", text: "Ouvrir", hidden: true, onclick: () => ouvrir({ focus: true }) });
  const coche = el("span", { class: "d-fichiers-coche", hidden: true, "aria-hidden": "true" }, svg(ICONES.coche, 14));
  const ligneFile = el(
    "div",
    { class: "d-fichiers-file carte-taillee" },
    el("span", { class: "d-fichiers-exemple-icone", "aria-hidden": "true" }, svg(ICONES.audio, 16)),
    el("div", { class: "d-fichiers-file-corps" }, etatFile, el("div", { class: "d-fichiers-file-jauge" }, barre, pourcent)),
    coche,
    boutonOuvrir,
  );
  const sceneFile = el("div", { class: "d-fichiers-scene d-fichiers-scene--file", hidden: true }, titreFile, ligneFile, noteNonLu);

  /* Éditeur et export */
  const titreEditeur = el("h3", { class: "d-fichiers-titre-page", tabindex: "-1", text: TITRE });
  const lignes = el(
    "ol",
    { class: "d-fichiers-lignes", role: "list", "aria-label": "Transcription" },
    LIGNES.map(([debut, fin, texte], i) =>
      el(
        "li",
        { class: "d-fichiers-ligne", style: `--rang:${i}` },
        el("span", { class: "d-fichiers-temps" },
          el("span", { text: debut }),
          el("span", { class: "d-fichiers-temps-fin" }, el("span", { "aria-hidden": "true", text: `→ ${fin}` }), el("span", { class: "lecteur-seul", text: ` à ${fin}` }))),
        el("span", { class: "d-fichiers-ligne-texte", text: texte }),
      ),
    ),
  );
  const editeur = el(
    "section",
    { class: "d-fichiers-editeur", "aria-label": "Transcription" },
    el(
      "div",
      { class: "d-fichiers-editeur-entete" },
      el("p", { class: "d-fichiers-legende", text: "Transcription" }),
      el(
        "span",
        { class: "d-fichiers-lecture" },
        el("button", { type: "button", class: "d-fichiers-rond", "aria-disabled": "true", "aria-label": "Lire", title: "Lecture désactivée dans la démo" }, svg(ICONES.lecture, 12)),
        el("span", { class: "d-fichiers-second", text: "Lecture désactivée dans la démo" }),
      ),
    ),
    lignes,
  );

  const radios = {};
  const groupeFormats = el("div", { class: "d-fichiers-formats", role: "radiogroup", "aria-labelledby": "" });
  for (const [id, nom, ext] of FORMATS) {
    radios[id] = el(
      "button",
      { type: "button", role: "radio", class: "d-fichiers-format", "aria-checked": "false", tabindex: "-1", onclick: () => choisirFormat(id, { annonce: true }) },
      el("span", { text: nom }),
      el("span", { class: "d-fichiers-format-ext", text: ext }),
    );
    groupeFormats.append(radios[id]);
  }
  ecouter(groupeFormats, "keydown", (e) => {
    const ids = FORMATS.map((f) => f[0]);
    let i = ids.indexOf(format);
    if (e.key === "ArrowRight" || e.key === "ArrowDown") i = (i + 1) % ids.length;
    else if (e.key === "ArrowLeft" || e.key === "ArrowUp") i = (i - 1 + ids.length) % ids.length;
    else if (e.key === "Home") i = 0;
    else if (e.key === "End") i = ids.length - 1;
    else return;
    e.preventDefault();
    choisirFormat(ids[i], { annonce: true });
    radios[ids[i]].focus();
  });
  const uid = Math.random().toString(36).slice(2, 8);
  const titreExport = el("h4", { class: "d-fichiers-titre-section", id: `d-fichiers-export-${uid}`, text: "Exporter" });
  groupeFormats.setAttribute("aria-labelledby", titreExport.id);

  const nomApercu = el("span", { class: "d-fichiers-apercu-format" });
  const code = el("code", { class: "d-fichiers-code" });
  const pre = el("pre", { class: "d-fichiers-pre", tabindex: "0", "aria-label": "Extrait de l'export" }, code);
  const sansExtrait = el("p", { class: "d-fichiers-sans-extrait", hidden: true, text: "Aperçu montré dans la démo pour srt, Markdown et csv." });
  const statutCopie = el("span", { class: "d-fichiers-statut", "aria-hidden": "true" });
  const boutonCopier = el("button", { type: "button", class: "d-fichiers-bouton-app", onclick: () => copier() }, svg(ICONES.copier, 14), el("span", { text: "Copier" }));
  const corpsApercu = el("div", { class: "d-fichiers-apercu-corps" }, pre, sansExtrait);
  const apercu = el(
    "section",
    { class: "d-fichiers-apercu", "aria-labelledby": `d-fichiers-apercu-${uid}` },
    el(
      "div",
      { class: "d-fichiers-apercu-entete" },
      el("p", { class: "d-fichiers-legende", id: `d-fichiers-apercu-${uid}`, text: "Aperçu de l'export" }),
      nomApercu,
    ),
    corpsApercu,
    el("div", { class: "d-fichiers-apercu-pied" }, boutonCopier, statutCopie),
  );
  const exportBloc = el("section", { class: "d-fichiers-export", "aria-labelledby": titreExport.id }, titreExport, groupeFormats, apercu);

  const sceneEditeur = el(
    "div",
    { class: "d-fichiers-scene d-fichiers-scene--editeur", hidden: true },
    el("div", { class: "d-fichiers-entete" }, titreEditeur, el("p", { class: "d-fichiers-second d-fichiers-chiffres", text: `${FICHIER} · ${DUREE}` })),
    el("div", { class: "d-fichiers-grille" }, editeur, exportBloc),
  );

  const contenu = el("div", { class: "d-fichiers-contenu" }, sceneDepot, sceneFile, sceneEditeur);
  const fenetre = el(
    "div",
    { class: "d-fichiers-fenetre" },
    el(
      "div",
      { class: "d-fichiers-barre-titre", "aria-hidden": "true" },
      el("span", { class: "d-fichiers-ronds" }, el("span"), el("span"), el("span")),
      el("span", { class: "d-fichiers-titre-fenetre", text: "Klythi" }),
    ),
    el("div", { class: "d-fichiers-corps" }, laterale, contenu),
  );

  const boutonRecommencer = el("button", { type: "button", class: "bouton bouton--doux bouton--compact", text: "Recommencer", onclick: () => recommencer({ focus: true }) });
  const region = el(
    "div",
    { class: `d-fichiers${reduit ? " d-fichiers--reduit" : ""}`, role: "region", "aria-label": "Démonstration de la transcription d'un fichier" },
    el("p", { class: "d-fichiers-consigne", text: nb("Déposez le fichier d'exemple dans la zone, ou choisissez « Transcrire un fichier ».") }),
    fenetre,
    el("div", { class: "d-fichiers-commandes" }, boutonRecommencer),
    live,
  );
  root.replaceChildren(region);

  /* ------------------------------------------------- Glisser-déposer */
  // Le fichier n'est jamais lu : seuls les types annoncés sont consultés,
  // pour savoir si c'est la carte d'exemple.
  ecouter(carteExemple, "dragstart", (e) => {
    e.dataTransfer.setData(TYPE_GLISSE, FICHIER);
    e.dataTransfer.setData("text/plain", FICHIER);
    e.dataTransfer.effectAllowed = "copy";
    carteExemple.classList.add("est-tenue");
  });
  ecouter(carteExemple, "dragend", () => carteExemple.classList.remove("est-tenue"));
  let profondeur = 0;
  const survol = (oui) => {
    zone.classList.toggle("est-survolee", oui);
    texteZone.textContent = oui ? "Déposez pour transcrire" : "Déposez un fichier audio ou vidéo";
  };
  ecouter(zone, "dragenter", (e) => {
    if (etape !== "depot") return;
    e.preventDefault();
    profondeur += 1;
    survol(true);
  });
  ecouter(zone, "dragleave", () => {
    profondeur = Math.max(0, profondeur - 1);
    if (profondeur === 0) survol(false);
  });
  // Toute la démo accepte le dépôt : le navigateur n'ouvre pas le fichier.
  ecouter(region, "dragover", (e) => {
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = zone.contains(e.target) && etape === "depot" ? "copy" : "none";
  });
  ecouter(region, "drop", (e) => {
    e.preventDefault();
    profondeur = 0;
    survol(false);
    if (etape !== "depot" || !zone.contains(e.target)) return;
    const types = e.dataTransfer ? [...e.dataTransfer.types] : [];
    deposer({ exemple: types.includes(TYPE_GLISSE), focus: true });
  });

  /* --------------------------------------------------------- Étapes */
  function montrer(nom) {
    etape = nom;
    const scenes = { depot: sceneDepot, file: sceneFile, editeur: sceneEditeur };
    for (const [k, s] of Object.entries(scenes)) {
      const avant = s.hidden;
      s.hidden = k !== nom;
      if (avant && !s.hidden) rejouer(s, "d-fichiers-entre");
    }
    region.dataset.etape = nom;
  }

  let tTache = null;
  function deposer({ exemple, focus }) {
    if (etape !== "depot") return;
    montrer("file");
    noteNonLu.hidden = exemple;
    boutonOuvrir.hidden = true;
    coche.hidden = true;
    ligneFile.classList.remove("est-finie");
    rejouer(ligneFile, "d-fichiers-glisse");
    regler(0);
    etatFile.textContent = reduit ? "En attente" : `Transcription de ${FICHIER}…`;
    annoncer(`${LIVE.depot} ${exemple ? "" : `${LIVE.nonLu} `}${LIVE.enCours}`);
    if (focus) titreFile.focus();
    if (reduit) {
      barre.hidden = true;
      pourcent.hidden = true;
      tTache = attendre(900, terminer);
      return;
    }
    barre.hidden = false;
    pourcent.hidden = false;
    // Paliers irréguliers sur 2,4 s, comme une vraie file.
    const paliers = [[300, 8], [350, 23], [300, 37], [400, 52], [300, 64], [350, 81], [250, 93], [150, 100]];
    let i = 0;
    const pas = () => {
      const [ms, v] = paliers[i++];
      regler(v);
      tTache = i < paliers.length ? attendre(paliers[i][0], pas) : attendre(ms + 250, terminer);
    };
    tTache = attendre(paliers[0][0], pas);
  }
  function regler(v) {
    remplissage.style.setProperty("--valeur", String(v / 100));
    barre.setAttribute("aria-valuenow", String(v));
    pourcent.textContent = `${v}${NB}%`;
  }
  function terminer() {
    etatFile.textContent = "Transcription terminée";
    barre.hidden = true;
    pourcent.hidden = true;
    coche.hidden = false;
    boutonOuvrir.hidden = false;
    ligneFile.classList.add("est-finie");
    annoncer(LIVE.prete);
    if (region.contains(document.activeElement) || document.activeElement === document.body) boutonOuvrir.focus();
  }
  function ouvrir({ focus }) {
    montrer("editeur");
    rejouer(lignes, "d-fichiers-arrivee");
    rejouer(exportBloc, "d-fichiers-entre-tard");
    choisirFormat(format, { annonce: false });
    annoncer(LIVE.fin);
    if (focus) titreEditeur.focus();
  }

  function choisirFormat(id, { annonce }) {
    format = id;
    for (const [k, r] of Object.entries(radios)) {
      r.setAttribute("aria-checked", String(k === id));
      r.tabIndex = k === id ? 0 : -1;
    }
    const [, nom, ext] = FORMATS.find((f) => f[0] === id);
    nomApercu.textContent = `${nom} ${ext}`;
    const extrait = EXTRAITS[id];
    pre.hidden = !extrait;
    sansExtrait.hidden = !!extrait;
    boutonCopier.hidden = !extrait;
    statutCopie.textContent = "";
    if (extrait) code.textContent = extrait;
    rejouer(corpsApercu, "d-fichiers-entre");
    if (annonce) annoncer(LIVE.format(`${nom} ${ext}`));
  }

  let tStatut = null;
  async function copier() {
    const extrait = EXTRAITS[format];
    if (!extrait) return;
    try {
      if (!navigator.clipboard || !window.isSecureContext) throw new Error("presse-papiers indisponible");
      await navigator.clipboard.writeText(extrait);
      statutCopie.textContent = LIVE.copie;
      annoncer(LIVE.copie);
      clearTimeout(tStatut);
      tStatut = setTimeout(() => (statutCopie.textContent = ""), 3000);
    } catch {
      // Repli silencieux : l'extrait est sélectionné, prêt pour Ctrl+C.
      const sel = window.getSelection();
      if (sel) {
        const r = document.createRange();
        r.selectNodeContents(code);
        sel.removeAllRanges();
        sel.addRange(r);
      }
    }
  }

  function recommencer({ focus }) {
    taches.clear();
    tTache = null;
    format = "srt";
    statutCopie.textContent = "";
    montrer("depot");
    survol(false);
    if (focus) boutonTranscrire.focus();
  }

  /* --------------------------------------------- Pause hors écran */
  const io = new IntersectionObserver((entrees) => {
    for (const e of entrees) aLEcran = e.isIntersecting;
  });
  io.observe(region);
  ecouter(document, "visibilitychange", () => {
    ongletVisible = !document.hidden;
  });

  montrer("depot");
  void tTache;

  return {
    destroy() {
      clearInterval(horloge);
      clearTimeout(tAnnonce);
      clearTimeout(tStatut);
      taches.clear();
      io.disconnect();
      nettoyages.forEach((f) => f());
      root.replaceChildren();
    },
  };
}
