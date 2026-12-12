// Démo « dictee » : maintenir pour dicter, quatre modes, consigne sur la
// sélection, historique. Aucun micro, aucun son : la reconnaissance est
// simulée, les textes viennent de atelier/COPY.md.
//
// Maintien : souris, tactile, Espace ou Entrée sur le bouton, ou le raccourci
// de l'app (Ctrl+Espace, Option+Espace sur Mac) tant que le focus est dans la
// démo. Mouvement réduit : le bouton avance par étapes, le texte arrive d'un
// coup, l'onde devient une jauge fixe.

const APP = "Courrier";
const DUREE_MIN = 500; // en dessous, on demande de maintenir plus longtemps
const PAS_ONDE = 60;
const MISE_EN_FORME = 900;
const CLOCHE = [
  3, 5.5, 7, 8.2, 9.2, 10.1, 10.8, 11.4, 11.8, 12.1, 12.3, 12.3, 12.1, 11.8,
  11.4, 10.8, 10.1, 9.2, 8.2, 7, 5.5, 3,
];
const NB = " ";

const MODES = [
  {
    id: "brut",
    nom: "Texte brut",
    teinte: "var(--teinte-gray)",
    aide: "Le texte reconnu est collé tel quel, sans passer par le modèle de texte. Le plus rapide.",
    icone: "M3 4h10v1.5H3zM3 7.25h10v1.5H3zM3 10.5h6v1.5H3z",
  },
  {
    id: "nettoyage",
    nom: "Nettoyage",
    teinte: "var(--teinte-blue)",
    aide: "Ponctuation et majuscules remises, hésitations et répétitions retirées. Les mots restent les vôtres.",
    icone: "M8 1.5l1.6 4.9 4.9 1.6-4.9 1.6L8 14.5l-1.6-4.9L1.5 8l4.9-1.6z",
  },
  {
    id: "note",
    nom: "Note",
    teinte: "var(--teinte-green)",
    aide: "Note structurée : titres, puces, décisions et actions dégagées.".replace(" :", NB + ":"),
    icone:
      "M2.5 3.5h2v2h-2zM6.5 3.75h7v1.5h-7zM2.5 7h2v2h-2zM6.5 7.25h7v1.5h-7zM2.5 10.5h2v2h-2zM6.5 10.75h7v1.5h-7z",
  },
  {
    id: "consigne",
    nom: "Consigne sur la sélection",
    teinte: "var(--teinte-purple)",
    aide: `Sélectionnez un texte, dictez ce qu'il faut en faire («${NB}plus court${NB}», «${NB}en anglais${NB}»)${NB}: il est remplacé. Sans sélection, la dictée est collée telle quelle.`,
    icone: "M2.5 3h11v7.5H7L4 13v-2.5H2.5z",
  },
];

const PHRASES = [
  {
    brut: "euh salut Karim je voulais te dire que la maquette de la page d'accueil est prête enfin presque prête il me manque juste les photos de l'atelier tu peux euh tu peux me les envoyer avant jeudi midi",
    nettoyage: `Salut Karim, je voulais te dire que la maquette de la page d'accueil est presque prête. Il me manque juste les photos de l'atelier${NB}: tu peux me les envoyer avant jeudi midi${NB}?`,
    note: [
      { titre: "Maquette de la page d'accueil" },
      { puce: "Presque prête" },
      { puce: `Manque${NB}: les photos de l'atelier` },
      { titre: "Action" },
      { puce: `Karim${NB}: envoyer les photos de l'atelier, avant jeudi midi` },
    ],
  },
  {
    brut: "et euh pense à prévenir Sophie pour la réunion de lundi",
    nettoyage: "Et pense à prévenir Sophie pour la réunion de lundi.",
    note: [{ titre: "Action" }, { puce: "Prévenir Sophie pour la réunion de lundi" }],
  },
];

const SELECTION = PHRASES[0].nettoyage;
const CONSIGNES = {
  court: {
    dit: "plus court",
    resultat: `Karim, la maquette de l'accueil est presque prête. Peux-tu m'envoyer les photos de l'atelier avant jeudi midi${NB}?`,
  },
  anglais: {
    dit: "en anglais",
    resultat:
      "Hi Karim, the homepage mockup is almost ready. I'm only missing the workshop photos: could you send them to me before Thursday noon?",
    lang: "en",
  },
};

const HISTORIQUE_DEPART = [
  { heure: "9 h 30", extrait: "Le planning du deuxième trimestre tient en trois étapes", app: "Traitement de texte", mots: 41 },
  { heure: "9 h 12", extrait: "Idées pour le stand du salon de printemps", app: "Notes", mots: 18 },
];

const estMac = () => {
  const p =
    (navigator.userAgentData && navigator.userAgentData.platform) ||
    navigator.platform ||
    "";
  return /mac/i.test(p);
};

const el = (balise, classe, texte) => {
  const n = document.createElement(balise);
  if (classe) n.className = classe;
  if (texte != null) n.textContent = texte;
  return n;
};

const SVG_NS = "http://www.w3.org/2000/svg";
const icone = (d, classe, cote = 16) => {
  const svg = document.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("width", String(cote));
  svg.setAttribute("height", String(cote));
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("focusable", "false");
  if (classe) svg.setAttribute("class", classe);
  const p = document.createElementNS(SVG_NS, "path");
  p.setAttribute("d", d);
  p.setAttribute("fill", "currentColor");
  svg.append(p);
  return svg;
};

const MICRO =
  "M8 1.5a2.25 2.25 0 0 1 2.25 2.25v3.5a2.25 2.25 0 0 1-4.5 0v-3.5A2.25 2.25 0 0 1 8 1.5zM4 7a.75.75 0 0 1 .75.75 3.25 3.25 0 0 0 6.5 0 .75.75 0 0 1 1.5 0 4.75 4.75 0 0 1-4 4.69V14h-1.5v-1.56A4.75 4.75 0 0 1 3.25 7.75.75.75 0 0 1 4 7z";

/* Clé de comparaison d'un mot : minuscules, sans ponctuation. */
const cle = (mot) =>
  mot
    .toLowerCase()
    .replace(/[ .,:;?!«»]/g, "")
    .trim();

const compterMots = (texte) =>
  texte.split(/\s+/).filter((m) => /[\p{L}\p{N}]/u.test(m)).length;

/* Alignement mot à mot (plus longue sous-suite commune) entre le texte
   reconnu et le texte final : ce qui part, ce qui reste, ce qui arrive. */
const aligner = (avant, apres) => {
  const a = avant.map(cle);
  const b = apres.map(cle);
  const n = a.length;
  const m = b.length;
  const t = Array.from({ length: n + 1 }, () => new Array(m + 1).fill(0));
  for (let i = n - 1; i >= 0; i -= 1) {
    for (let j = m - 1; j >= 0; j -= 1) {
      t[i][j] = a[i] && a[i] === b[j] ? t[i + 1][j + 1] + 1 : Math.max(t[i + 1][j], t[i][j + 1]);
    }
  }
  const suite = [];
  let i = 0;
  let j = 0;
  while (i < n || j < m) {
    if (i < n && j < m && a[i] && a[i] === b[j]) {
      suite.push({ sorte: avant[i] === apres[j] ? "reste" : "change", avant: avant[i], apres: apres[j] });
      i += 1;
      j += 1;
    } else if (j < m && (i >= n || t[i][j + 1] >= t[i + 1][j])) {
      suite.push({ sorte: "arrive", apres: apres[j] });
      j += 1;
    } else {
      suite.push({ sorte: "part", avant: avant[i] });
      i += 1;
    }
  }
  return suite;
};

export function mount(root, { reducedMotion = false } = {}) {
  const fixe = !!reducedMotion;
  const mac = estMac();
  const modif = mac ? "Option" : "Ctrl";
  const raccourci = `${modif}+Espace`;
  const uid = `d-dictee-${Math.random().toString(36).slice(2, 8)}`;

  /* ------------------------------------------------------------- État */
  let mode = "nettoyage";
  let phrase = 0;
  let consigne = "court";
  let selectionActive = true; // en mode consigne : le paragraphe est sélectionné
  let remplacee = false; // la sélection a été remplacée
  let dicte = false; // une phrase a été dictée : changer de mode la rejoue
  let etat = "repos"; // repos, ecoute, fin, miseEnForme, colle
  let source = null; // pointeur, touche, raccourci, clic, auto
  let debut = 0;
  let finMaintien = 0;
  let motsAttendus = [];
  let motsMontres = 0;
  let enApercuHud = false;
  let minute = 41;
  let historique = HISTORIQUE_DEPART.slice();
  const onde = CLOCHE.map(() => 0);
  let lisse = 0.4;

  /* Minuteurs par groupe : on sait toujours quoi annuler. */
  const minuteurs = { dictee: new Set(), transfo: new Set(), annonce: new Set(), hud: new Set() };
  const plus = (groupe, fn, ms) => {
    const id = setTimeout(() => {
      minuteurs[groupe].delete(id);
      fn();
    }, ms);
    minuteurs[groupe].add(id);
    return id;
  };
  const vider = (groupe) => {
    for (const id of minuteurs[groupe]) clearTimeout(id);
    minuteurs[groupe].clear();
  };
  let intervalleOnde = 0;
  let modeAnnonce = 0;

  /* ------------------------------------------------------------- DOM */
  const cadre = el("div", "d-dictee");
  cadre.setAttribute("role", "region");
  cadre.setAttribute("aria-label", "Démonstration de la dictée");
  if (fixe) cadre.classList.add("d-dictee--fixe");
  const grille = el("div", "d-dictee-grille");

  /* Panneau de contrôle */
  const panneau = el("div", "d-dictee-panneau d-dictee-panneau--modes carte-taillee");
  const commandes = el("div", "d-dictee-panneau d-dictee-panneau--commandes carte-taillee");
  if (!fixe) {
    commandes.append(
      el("p", "d-dictee-usage", "Maintenez le bouton ou la barre d'espace pour dicter, puis relâchez."),
    );
  }

  const groupeModes = el("fieldset", "d-dictee-modes");
  groupeModes.setAttribute("role", "radiogroup");
  const legende = el("legend", "legende d-dictee-modes__titre", "Mode");
  legende.id = `${uid}-modes`;
  groupeModes.setAttribute("aria-labelledby", legende.id);
  groupeModes.append(legende);
  const radios = new Map();
  for (const m of MODES) {
    const ligne = el("label", "d-dictee-mode");
    const entree = el("input", "d-dictee-mode__entree");
    entree.type = "radio";
    entree.name = `${uid}-mode`;
    entree.value = m.id;
    entree.checked = m.id === mode;
    const carre = el("span", "d-dictee-mode__icone");
    carre.style.setProperty("--d-dictee-teinte", m.teinte);
    carre.setAttribute("aria-hidden", "true");
    carre.append(icone(m.icone, "", 14));
    ligne.append(entree, carre, el("span", "d-dictee-mode__nom", m.nom));
    groupeModes.append(ligne);
    radios.set(m.id, entree);
  }
  const aide = el("p", "d-dictee-aide");
  aide.id = `${uid}-aide`;

  const blocConsigne = el("div", "d-dictee-consignes");
  blocConsigne.append(
    el("p", "d-dictee-consignes__texte", "Le paragraphe est sélectionné. Maintenez le bouton et choisissez la consigne à dicter."),
  );
  const choixConsignes = el("div", "d-dictee-consignes__choix");
  const boutonsConsigne = new Map();
  for (const [id, c] of Object.entries(CONSIGNES)) {
    const b = el("button", "d-dictee-puce", `«${NB}${c.dit}${NB}»`);
    b.type = "button";
    b.dataset.consigne = id;
    boutonsConsigne.set(id, b);
    choixConsignes.append(b);
  }
  blocConsigne.append(choixConsignes);

  const dicter = el("button", "bouton bouton--doux d-dictee-dicter");
  dicter.type = "button";
  const dicterTexte = el("span", "d-dictee-dicter__texte");
  const touches = el("span", "touches d-dictee-dicter__touches");
  touches.setAttribute("aria-hidden", "true");
  const toucheModif = el("span", "touche", modif);
  const toucheEspace = el("span", "touche", "Espace");
  touches.append(toucheModif, el("span", "touches__plus", "+"), toucheEspace);
  dicter.append(dicterTexte, touches);

  panneau.append(groupeModes, aide);
  commandes.append(blocConsigne, dicter);
  if (!fixe) {
    const aideClavier = el("p", "d-dictee-clavier", "Au clavier, placez-vous sur le bouton et maintenez Espace.");
    aideClavier.id = `${uid}-clavier`;
    dicter.setAttribute("aria-describedby", aideClavier.id);
    commandes.append(aideClavier);
  }

  const actions = el("div", "d-dictee-actions");
  const voirReconnu = el("button", "bouton bouton--doux bouton--compact", "Voir le texte reconnu");
  voirReconnu.type = "button";
  voirReconnu.setAttribute("aria-expanded", "false");
  voirReconnu.setAttribute("aria-controls", `${uid}-reconnu`);
  const autre = el("button", "bouton bouton--doux bouton--compact", "Essayer une autre phrase");
  autre.type = "button";
  const recommencer = el("button", "bouton bouton--doux bouton--compact", "Recommencer");
  recommencer.type = "button";
  actions.append(voirReconnu, autre, recommencer);
  commandes.append(actions);

  /* Fausse fenêtre « Courrier » */
  const scene = el("div", "d-dictee-suite");
  const fenetre = el("div", "d-dictee-fenetre");
  const barre = el("div", "d-dictee-barre");
  const ronds = el("span", "d-dictee-ronds");
  ronds.setAttribute("aria-hidden", "true");
  ronds.append(el("span"), el("span"), el("span"));
  barre.append(ronds, el("span", "d-dictee-titre", APP));

  const interieur = el("div", "d-dictee-interieur");
  const laterale = el("div", "d-dictee-laterale");
  laterale.setAttribute("aria-hidden", "true");
  const dossiers = [
    ["Boîte de réception", "M2 3h12v10H2zM3.5 4.5v4h2.75l.75 1.5h2l.75-1.5h2.75v-4z", false],
    ["Brouillons", "M4 1.5h5.5L12 4v10.5H4zM5.5 3v10h5V5H8.5V3z", true],
    ["Envoyés", "M1.5 7.5 14.5 2 11 14 8 9.5zM8.8 8.6l1.9 2.9 2-7z", false],
  ];
  for (const [nom, d, actif] of dossiers) {
    const l = el("div", actif ? "d-dictee-dossier d-dictee-dossier--actif" : "d-dictee-dossier");
    l.append(icone(d, "", 16), el("span", "", nom));
    laterale.append(l);
  }

  const message = el("div", "d-dictee-message");
  const champ = (libelle, valeur) => {
    const l = el("div", "d-dictee-champ");
    l.append(el("span", "d-dictee-champ__libelle", `${libelle}${NB}:`), el("span", "", valeur));
    return l;
  };
  const corps = el("div", "d-dictee-corps");
  corps.setAttribute("role", "textbox");
  corps.setAttribute("aria-multiline", "true");
  corps.setAttribute("aria-readonly", "true");
  corps.setAttribute("aria-label", "Corps du message");
  corps.tabIndex = 0;
  const zoneSel = el("div", "d-dictee-zone-sel");
  const zoneDictee = el("div", "d-dictee-zone-dictee");
  corps.append(zoneSel, zoneDictee);
  message.append(champ("À", "Karim"), champ("Objet", "Maquette de l'accueil"), corps);
  interieur.append(laterale, message);

  /* HUD de l'app : bulle en bas au centre de la fenêtre */
  const hud = el("div", "d-dictee-hud");
  hud.setAttribute("aria-hidden", "true");
  hud.dataset.etat = "repos";
  const hudApercu = el("p", "d-dictee-hud__apercu");
  const hudLigne = el("div", "d-dictee-hud__ligne");
  const hudMicro = icone(MICRO, "d-dictee-hud__micro", 14);
  const hudOnde = el("span", "onde d-dictee-hud__onde");
  const barres = CLOCHE.map((plafond) => {
    const b = el("span");
    b.style.setProperty("--plafond", `${plafond}px`);
    b.style.setProperty("--niveau", "0");
    hudOnde.append(b);
    return b;
  });
  const hudRoue = el("span", "roue d-dictee-hud__roue");
  const hudLibelle = el("span", "d-dictee-hud__libelle");
  const hudPuce = el("span", "d-dictee-hud__puce");
  const hudDuree = el("span", "d-dictee-hud__duree");
  hudLigne.append(hudMicro, hudOnde, hudRoue, hudLibelle, el("span", "d-dictee-hud__espace"), hudPuce, hudDuree);
  const hudBarre = el("span", "d-dictee-hud__barre");
  hudBarre.append(el("span"));
  hud.append(hudApercu, hudLigne, hudBarre);

  fenetre.append(barre, interieur, hud);

  /* Texte reconnu, historique */
  const reconnu = el("div", "d-dictee-reconnu");
  reconnu.id = `${uid}-reconnu`;
  reconnu.hidden = true;
  const reconnuTexte = el("p", "d-dictee-reconnu__texte");
  reconnu.append(el("p", "legende", "Texte reconnu, avant mise en forme"), reconnuTexte);

  const blocHistorique = el("div", "d-dictee-historique");
  const titreHistorique = el("p", "legende", "Historique");
  titreHistorique.id = `${uid}-historique`;
  const listeHistorique = el("ol", "d-dictee-historique__liste");
  listeHistorique.setAttribute("role", "list");
  listeHistorique.setAttribute("aria-labelledby", titreHistorique.id);
  blocHistorique.append(titreHistorique, listeHistorique);

  scene.append(reconnu, blocHistorique);

  const annonce = el("p", "lecteur-seul");
  annonce.setAttribute("aria-live", "polite");
  annonce.setAttribute("aria-atomic", "true");

  grille.append(panneau, fenetre, commandes, scene);
  cadre.append(grille, annonce);
  root.append(cadre);

  /* ------------------------------------------------------ Aides de rendu */
  const nomMode = (id = mode) => MODES.find((m) => m.id === id).nom;

  const annoncer = (texte) => {
    vider("annonce");
    annonce.textContent = "";
    plus("annonce", () => {
      annonce.textContent = texte;
    }, 60);
  };

  const libelleBouton = () => {
    let t;
    if (fixe) {
      if (etat === "ecoute" || etat === "miseEnForme") t = "Étape suivante";
      else if (etat === "colle") t = "Dicter à nouveau";
      else t = "Dicter";
    } else if (etat === "ecoute") t = "Relâchez pour écrire";
    else if (etat === "repos" && !dicte && !remplacee) t = "Maintenir pour dicter";
    else t = "Dicter à nouveau";
    dicterTexte.textContent = t;
    const occupe = !fixe && (etat === "fin" || etat === "miseEnForme");
    if (occupe) dicter.setAttribute("aria-disabled", "true");
    else dicter.removeAttribute("aria-disabled");
    const enfonce = etat === "ecoute";
    toucheModif.classList.toggle("est-enfoncee", enfonce);
    toucheEspace.classList.toggle("est-enfoncee", enfonce);
    dicter.classList.toggle("d-dictee-dicter--ecoute", enfonce);
  };

  const majPanneau = () => {
    const m = MODES.find((x) => x.id === mode);
    aide.textContent = m.aide;
    blocConsigne.hidden = mode !== "consigne";
    for (const [id, b] of boutonsConsigne) {
      b.setAttribute("aria-pressed", String(id === consigne && mode === "consigne"));
    }
    hudPuce.textContent = mode === "consigne" ? "Consigne" : m.nom;
    for (const [id, r] of radios) r.checked = id === mode;
  };

  const poserOnde = () => {
    barres.forEach((b, i) => b.style.setProperty("--niveau", onde[i].toFixed(3)));
  };

  const hudEtat = (e, details = {}) => {
    vider("hud");
    hud.dataset.etat = e;
    hudApercu.textContent = "";
    hudApercu.hidden = true;
    hudDuree.textContent = "";
    if (e === "repos") {
      hudLibelle.textContent = raccourci;
    } else if (e === "ecoute") {
      hudLibelle.textContent = "Écoute…";
      hudDuree.textContent = "0:00";
    } else if (e === "miseEnForme") {
      hudLibelle.textContent = "Mise en forme…";
    } else if (e === "colle") {
      hudLibelle.textContent = "Collé";
      hudDuree.textContent = `${details.mots} mots`;
    } else if (e === "conseil") {
      hudLibelle.textContent = "Maintenez un peu plus longtemps pour dicter.";
      plus("hud", () => hudEtat("repos"), 2600);
    }
  };

  const demarrerOnde = () => {
    arreterOnde();
    onde.fill(0);
    lisse = 0.4;
    if (fixe) {
      // Jauge fixe : barres allumées jusqu'au niveau, les autres éteintes.
      const allumees = Math.round(0.7 * CLOCHE.length);
      barres.forEach((b, i) => b.classList.toggle("d-dictee-eteinte", i >= allumees));
      return;
    }
    poserOnde();
    intervalleOnde = setInterval(() => {
      const parle = motsMontres < motsAttendus.length && Math.random() > 0.1;
      const cible = parle ? 0.35 + Math.random() * 0.65 : 0.05 + Math.random() * 0.1;
      lisse += (cible - lisse) * 0.55;
      onde.shift();
      onde.push(lisse);
      poserOnde();
      const s = Math.floor((performance.now() - debut) / 1000);
      hudDuree.textContent = `0:${String(s).padStart(2, "0")}`;
    }, PAS_ONDE);
  };
  const arreterOnde = () => {
    if (intervalleOnde) clearInterval(intervalleOnde);
    intervalleOnde = 0;
    onde.fill(0);
    poserOnde();
  };

  /* ------------------------------------------------------- Corps du message */
  const motSpan = (texte, classe = "") => {
    const s = el("span", `d-dictee-mot ${classe}`.trim(), texte);
    s.style.setProperty("--l", String(texte.length));
    return s;
  };

  const paragrapheMots = (mots, classe) => {
    const p = el("p", classe);
    for (const m of mots) p.append(motSpan(m));
    return p;
  };

  const rendreFinal = (cible, conteneur, anime) => {
    conteneur.textContent = "";
    if (cible.lignes) {
      let liste = null;
      cible.lignes.forEach((l, rang) => {
        if (l.titre) {
          liste = null;
          const t = el("p", "d-dictee-note__titre", l.titre);
          if (anime) {
            t.classList.add("d-dictee-entre");
            t.style.setProperty("--rang", String(rang));
          }
          conteneur.append(t);
        } else {
          if (!liste) {
            liste = el("ul", "d-dictee-note__liste");
            conteneur.append(liste);
          }
          const li = el("li", "", l.puce);
          if (anime) {
            li.classList.add("d-dictee-entre", "d-dictee-entre--puce");
            li.style.setProperty("--rang", String(rang));
          }
          liste.append(li);
        }
      });
      return;
    }
    const p = paragrapheMots(cible.texte.split(" "), "d-dictee-texte");
    if (anime) p.classList.add("d-dictee-entre");
    conteneur.append(p);
  };

  const cibleDe = (m, ph) => {
    const P = PHRASES[ph];
    if (m === "note") return { lignes: P.note };
    if (m === "nettoyage") return { texte: P.nettoyage };
    return { texte: P.brut };
  };

  /* Du texte reconnu (gris) au texte du mode : les mots en trop partent,
     la ponctuation et les majuscules arrivent, ou la note se met en puces. */
  const transformer = (cible, conteneur, anime) => {
    vider("transfo");
    if (!anime || fixe) {
      rendreFinal(cible, conteneur, false);
      return;
    }
    const p = conteneur.querySelector(".d-dictee-texte");
    const avant = PHRASES[phrase].brut.split(" ");
    if (cible.lignes) {
      if (p) p.classList.add("d-dictee-part");
      plus("transfo", () => rendreFinal(cible, conteneur, true), 200);
      return;
    }
    const suite = aligner(avant, cible.texte.split(" "));
    const nouveau = el("p", "d-dictee-texte d-dictee-texte--transfo");
    const aChanger = [];
    for (const s of suite) {
      if (s.sorte === "part") {
        nouveau.append(motSpan(s.avant, "d-dictee-mot--part"));
      } else if (s.sorte === "arrive") {
        nouveau.append(motSpan(s.apres, "d-dictee-mot--arrive"));
      } else if (s.sorte === "change") {
        const span = motSpan(s.avant, "d-dictee-mot--avant");
        aChanger.push([span, s.apres]);
        nouveau.append(span);
      } else {
        nouveau.append(motSpan(s.apres));
      }
    }
    conteneur.textContent = "";
    conteneur.append(nouveau);
    // Le gris passe au blanc tout de suite ; puis les mots changent.
    requestAnimationFrame(() => nouveau.classList.add("d-dictee-texte--pose"));
    plus("transfo", () => {
      for (const [span, texte] of aChanger) {
        span.textContent = texte;
        span.style.setProperty("--l", String(texte.length));
        span.classList.remove("d-dictee-mot--avant");
        span.classList.add("d-dictee-mot--change");
      }
    }, 450);
    plus("transfo", () => {
      // Fin : on retire ce qui est parti, le texte devient un texte simple.
      rendreFinal(cible, conteneur, false);
    }, 1900);
  };

  const rendreSelection = (anime) => {
    zoneSel.textContent = "";
    zoneSel.append(el("p", "legende d-dictee-zone-sel__legende", "Sélection"));
    const p = el("p", "d-dictee-texte-simple");
    const s = el("span", "d-dictee-selection", SELECTION);
    p.append(s);
    if (anime && !fixe) p.classList.add("d-dictee-entre");
    zoneSel.append(p);
  };

  const rendreRemplace = (anime) => {
    const c = CONSIGNES[consigne];
    zoneSel.textContent = "";
    zoneSel.append(el("p", "legende d-dictee-zone-sel__legende", "Remplacé par"));
    const p = el("p", "d-dictee-texte-simple", c.resultat);
    if (c.lang) p.lang = c.lang;
    if (anime && !fixe) p.classList.add("d-dictee-entre", "d-dictee-remplace");
    zoneSel.append(p);
  };

  /* Le corps tel qu'il doit être au repos, sans animation. */
  const rendrePose = () => {
    vider("transfo");
    zoneDictee.textContent = "";
    zoneSel.textContent = "";
    if (mode === "consigne") {
      if (selectionActive) rendreSelection(false);
      else if (remplacee) rendreRemplace(false);
      if (dicte && !selectionActive) rendreFinal({ texte: PHRASES[phrase].brut }, zoneDictee, false);
      return;
    }
    if (dicte) rendreFinal(cibleDe(mode, phrase), zoneDictee, false);
  };

  const majReconnu = () => {
    reconnuTexte.textContent = PHRASES[phrase].brut;
  };

  const rendreHistorique = (nouvelle) => {
    listeHistorique.textContent = "";
    historique.slice(0, 5).forEach((h, i) => {
      const li = el("li", "d-dictee-historique__ligne");
      if (i === 0 && nouvelle && !fixe) li.classList.add("d-dictee-historique__ligne--neuve");
      const heure = el("span", "d-dictee-historique__heure", h.heure);
      const extrait = el("span", "d-dictee-historique__extrait", h.extrait);
      const app = el("span", "d-dictee-historique__app", `${h.app}, ${h.mots} mots`);
      li.append(heure, extrait, app);
      listeHistorique.append(li);
    });
  };

  /* --------------------------------------------------------- La dictée */
  const montrerMot = () => {
    const mot = motsAttendus[motsMontres];
    motsMontres += 1;
    if (enApercuHud) {
      hudApercu.hidden = false;
      hudApercu.textContent = `«${NB}${motsAttendus.slice(0, motsMontres).join(" ")}${NB}»`;
      return;
    }
    let p = zoneDictee.querySelector(".d-dictee-texte--apercu");
    if (!p) {
      p = el("p", "d-dictee-texte d-dictee-texte--apercu");
      zoneDictee.append(p);
    }
    const s = motSpan(mot, fixe ? "" : "d-dictee-mot--neuf");
    p.append(s);
    corps.scrollTop = corps.scrollHeight;
  };

  const planifierMots = () => {
    let t = 220;
    for (let k = 0; k < motsAttendus.length; k += 1) {
      plus("dictee", () => {
        if (etat === "ecoute") montrerMot();
      }, t);
      t += 90 + Math.random() * 50;
    }
    return t;
  };

  const demarrer = (src) => {
    if (etat === "ecoute" || etat === "fin" || etat === "miseEnForme") return;
    clearTimeout(modeAnnonce);
    vider("dictee");
    vider("transfo");
    vider("hud");
    etat = "ecoute";
    source = src;
    debut = performance.now();
    motsMontres = 0;
    enApercuHud = mode === "consigne" && selectionActive;
    motsAttendus = (enApercuHud ? CONSIGNES[consigne].dit : PHRASES[phrase].brut).split(" ");
    if (!enApercuHud) {
      zoneDictee.textContent = "";
      if (mode !== "consigne") zoneSel.textContent = "";
    }
    hudEtat("ecoute");
    demarrerOnde();
    libelleBouton();
    annoncer(fixe ? "Écoute." : "Écoute. Relâchez pour écrire.");
    if (fixe) {
      // Le texte reconnu arrive d'un coup.
      while (motsMontres < motsAttendus.length) montrerMot();
      return;
    }
    return planifierMots();
  };

  const coller = () => {
    vider("dictee");
    etat = "colle";
    let texteColle;
    let fin;
    if (enApercuHud) {
      rendreRemplace(true);
      selectionActive = false;
      remplacee = true;
      texteColle = CONSIGNES[consigne].resultat;
      fin = `Sélection remplacée, consigne «${NB}${CONSIGNES[consigne].dit}${NB}».`;
    } else if (mode === "consigne") {
      transformer({ texte: PHRASES[phrase].brut }, zoneDictee, true);
      texteColle = PHRASES[phrase].brut;
      dicte = true;
    } else {
      const cible = cibleDe(mode, phrase);
      transformer(cible, zoneDictee, true);
      texteColle = cible.lignes ? cible.lignes.map((l) => l.titre || l.puce).join(" ") : cible.texte;
      if (mode !== "brut") fin = `Texte collé dans ${APP}, mode ${nomMode()}.`;
      dicte = true;
    }
    const mots = compterMots(texteColle);
    hudEtat("colle", { mots });
    arreterOnde();
    const extrait = texteColle.length > 60 ? `${texteColle.slice(0, 58).trimEnd()}…` : texteColle;
    historique.unshift({ heure: `9 h ${Math.min(minute, 59)}`, extrait, app: APP, mots });
    minute += 1;
    rendreHistorique(true);
    majReconnu();
    libelleBouton();
    if (fin) annoncer(fin);
  };

  const traiter = () => {
    arreterOnde();
    if (mode === "brut" || (mode === "consigne" && !enApercuHud)) {
      annoncer(
        mode === "brut"
          ? `Texte collé dans ${APP}, sans mise en forme.`
          : `Aucune sélection${NB}: la dictée est collée telle quelle.`,
      );
      if (fixe) coller();
      else plus("dictee", coller, 250);
      return;
    }
    etat = "miseEnForme";
    hudEtat("miseEnForme");
    libelleBouton();
    annoncer("Mise en forme par le modèle local.");
    if (!fixe) plus("dictee", coller, MISE_EN_FORME);
  };

  const relacher = () => {
    if (etat !== "ecoute") return;
    finMaintien = performance.now();
    const duree = finMaintien - debut;
    if (!fixe && duree < DUREE_MIN && source !== "auto") {
      // Trop court : rien n'est écrit, on dit de maintenir plus longtemps.
      vider("dictee");
      etat = "repos";
      arreterOnde();
      rendrePose();
      hudEtat("conseil");
      libelleBouton();
      annoncer("Maintenez un peu plus longtemps pour dicter.");
      return;
    }
    // Relâché avant la fin de la phrase : la reconnaissance se termine vite.
    etat = "fin";
    libelleBouton();
    vider("dictee");
    const finir = () => {
      if (motsMontres < motsAttendus.length) {
        montrerMot();
        plus("dictee", finir, 30);
      } else {
        traiter();
      }
    };
    if (fixe) {
      while (motsMontres < motsAttendus.length) montrerMot();
      traiter();
    } else {
      finir();
    }
  };

  /* Mouvement réduit : un clic par étape. */
  const etapeSuivante = () => {
    if (etat === "repos" || etat === "colle") demarrer("clic");
    else if (etat === "ecoute") relacher();
    else if (etat === "miseEnForme") coller();
  };

  /* Activation sans maintien (lecteur d'écran, commande vocale) : la
     dictée se fait toute seule, comme si le bouton était tenu. */
  const dicteeAuto = () => {
    const duree = demarrer("auto");
    if (duree) plus("dictee", relacher, duree + 300);
  };

  /* ----------------------------------------------------------- Modes */
  const choisirMode = (id) => {
    if (id === mode) return;
    if (etat === "ecoute" || etat === "fin" || etat === "miseEnForme") {
      majPanneau(); // pas de changement pendant une dictée
      return;
    }
    const ancien = mode;
    mode = id;
    etat = "repos";
    hudEtat("repos");
    majPanneau();
    libelleBouton();
    clearTimeout(modeAnnonce);
    modeAnnonce = setTimeout(() => annoncer(`Mode ${nomMode()} choisi.`), 350);

    vider("transfo");
    if (mode === "consigne") {
      selectionActive = true;
      remplacee = false;
      zoneDictee.textContent = "";
      rendreSelection(true);
      return;
    }
    zoneSel.textContent = "";
    if (!dicte) {
      zoneDictee.textContent = "";
      return;
    }
    // Rejouer sur le même texte reconnu : il revient en gris, puis se met
    // en forme selon le nouveau mode.
    if (fixe) {
      rendreFinal(cibleDe(mode, phrase), zoneDictee, false);
      return;
    }
    zoneDictee.textContent = "";
    const p = paragrapheMots(PHRASES[phrase].brut.split(" "), "d-dictee-texte d-dictee-texte--apercu");
    if (ancien !== "brut") p.classList.add("d-dictee-entre");
    zoneDictee.append(p);
    plus("transfo", () => transformer(cibleDe(mode, phrase), zoneDictee, true), 380);
  };

  const choisirConsigne = (id) => {
    if (etat === "ecoute" || etat === "fin" || etat === "miseEnForme") return;
    consigne = id;
    selectionActive = true;
    remplacee = false;
    etat = "repos";
    hudEtat("repos");
    zoneDictee.textContent = "";
    rendreSelection(true);
    majPanneau();
    libelleBouton();
  };

  const remettre = () => {
    vider("dictee");
    vider("transfo");
    vider("hud");
    clearTimeout(modeAnnonce);
    arreterOnde();
    mode = "nettoyage";
    phrase = 0;
    consigne = "court";
    selectionActive = true;
    remplacee = false;
    dicte = false;
    etat = "repos";
    source = null;
    minute = 41;
    historique = HISTORIQUE_DEPART.slice();
    reconnu.hidden = true;
    voirReconnu.setAttribute("aria-expanded", "false");
    voirReconnu.textContent = "Voir le texte reconnu";
    zoneSel.textContent = "";
    zoneDictee.textContent = "";
    hudEtat("repos");
    majPanneau();
    majReconnu();
    rendreHistorique(false);
    libelleBouton();
  };

  /* ------------------------------------------------------- Écouteurs */
  const occupe = () => etat === "fin" || etat === "miseEnForme";
  let pointeurActif = null;

  const surPointeurBas = (e) => {
    if (fixe || e.button !== 0 || occupe()) return;
    pointeurActif = e.pointerId;
    try {
      dicter.setPointerCapture(e.pointerId);
    } catch {
      /* capture impossible : pointerup suffira */
    }
    demarrer("pointeur");
  };
  const surPointeurHaut = (e) => {
    if (pointeurActif == null || e.pointerId !== pointeurActif) return;
    pointeurActif = null;
    if (source === "pointeur") relacher();
  };
  const surClic = () => {
    if (fixe) {
      etapeSuivante();
      return;
    }
    // Un clic qui ne suit pas un maintien : activation sans pointeur.
    if (performance.now() - finMaintien < 400 || pointeurActif != null) return;
    if (etat === "repos" || etat === "colle") dicteeAuto();
  };
  const surMenu = (e) => e.preventDefault();

  const estEspace = (e) => e.code === "Space" || e.key === " " || e.key === "Spacebar";
  const toucheModifEnfoncee = (e) => (mac ? e.altKey : e.ctrlKey);

  const surToucheBouton = (e) => {
    if (fixe) return; // le clic natif fait l'étape
    if (e.ctrlKey || e.altKey || e.metaKey || e.shiftKey) return;
    if (!estEspace(e) && e.key !== "Enter") return;
    e.preventDefault();
    e.stopPropagation();
    if (e.repeat || occupe()) return;
    demarrer(estEspace(e) ? "espace" : "entree");
  };
  const surToucheBoutonHaut = (e) => {
    if (fixe) return;
    if ((estEspace(e) && source === "espace") || (e.key === "Enter" && source === "entree")) {
      e.preventDefault();
      relacher();
    } else if (estEspace(e) || e.key === "Enter") {
      e.preventDefault();
    }
  };

  /* Raccourci de l'app, seulement quand le focus est dans la démo :
     l'écouteur est posé sur la démo, jamais sur la page. */
  const surToucheDemo = (e) => {
    if (!estEspace(e) || !toucheModifEnfoncee(e) || e.metaKey) return;
    e.preventDefault();
    if (e.repeat) return;
    if (fixe) {
      etapeSuivante();
      return;
    }
    if (!occupe()) demarrer("raccourci");
  };
  const surToucheDemoHaut = (e) => {
    if (source !== "raccourci" || etat !== "ecoute") return;
    const modifLache = mac ? e.key === "Alt" : e.key === "Control";
    if (estEspace(e) || modifLache) {
      e.preventDefault();
      relacher();
    }
  };
  const surSortieFocus = (e) => {
    if (e.relatedTarget && cadre.contains(e.relatedTarget)) return;
    if (source === "raccourci" || source === "espace" || source === "entree") relacher();
  };
  const surFlou = () => {
    if (source !== "auto" && source !== "clic") relacher();
  };
  const surVisibilite = () => {
    if (document.hidden) surFlou();
  };

  const surChangeMode = (e) => {
    const t = e.target;
    if (t instanceof HTMLInputElement && t.type === "radio" && t.checked) choisirMode(t.value);
  };
  const surConsigne = (e) => {
    const b = e.target instanceof Element ? e.target.closest("[data-consigne]") : null;
    if (b) choisirConsigne(b.dataset.consigne);
  };
  const surVoirReconnu = () => {
    const ouvert = reconnu.hidden;
    reconnu.hidden = !ouvert;
    voirReconnu.setAttribute("aria-expanded", String(ouvert));
    voirReconnu.textContent = ouvert ? "Masquer le texte reconnu" : "Voir le texte reconnu";
  };
  const surAutre = () => {
    if (occupe() || etat === "ecoute") return;
    phrase = phrase === 0 ? 1 : 0;
    dicte = false;
    etat = "repos";
    hudEtat("repos");
    if (mode === "consigne" && !selectionActive) zoneDictee.textContent = "";
    else rendrePose();
    majReconnu();
    libelleBouton();
  };
  const surRecommencer = () => {
    remettre();
    annoncer("Démonstration remise à zéro.");
  };

  dicter.addEventListener("pointerdown", surPointeurBas);
  dicter.addEventListener("pointerup", surPointeurHaut);
  dicter.addEventListener("pointercancel", surPointeurHaut);
  dicter.addEventListener("lostpointercapture", surPointeurHaut);
  dicter.addEventListener("click", surClic);
  dicter.addEventListener("contextmenu", surMenu);
  dicter.addEventListener("keydown", surToucheBouton);
  dicter.addEventListener("keyup", surToucheBoutonHaut);
  cadre.addEventListener("keydown", surToucheDemo);
  cadre.addEventListener("keyup", surToucheDemoHaut);
  cadre.addEventListener("focusout", surSortieFocus);
  groupeModes.addEventListener("change", surChangeMode);
  choixConsignes.addEventListener("click", surConsigne);
  voirReconnu.addEventListener("click", surVoirReconnu);
  autre.addEventListener("click", surAutre);
  recommencer.addEventListener("click", surRecommencer);
  window.addEventListener("blur", surFlou);
  document.addEventListener("visibilitychange", surVisibilite);

  remettre();

  return {
    destroy() {
      for (const g of Object.keys(minuteurs)) vider(g);
      clearTimeout(modeAnnonce);
      if (intervalleOnde) clearInterval(intervalleOnde);
      dicter.removeEventListener("pointerdown", surPointeurBas);
      dicter.removeEventListener("pointerup", surPointeurHaut);
      dicter.removeEventListener("pointercancel", surPointeurHaut);
      dicter.removeEventListener("lostpointercapture", surPointeurHaut);
      dicter.removeEventListener("click", surClic);
      dicter.removeEventListener("contextmenu", surMenu);
      dicter.removeEventListener("keydown", surToucheBouton);
      dicter.removeEventListener("keyup", surToucheBoutonHaut);
      cadre.removeEventListener("keydown", surToucheDemo);
      cadre.removeEventListener("keyup", surToucheDemoHaut);
      cadre.removeEventListener("focusout", surSortieFocus);
      groupeModes.removeEventListener("change", surChangeMode);
      choixConsignes.removeEventListener("click", surConsigne);
      voirReconnu.removeEventListener("click", surVoirReconnu);
      autre.removeEventListener("click", surAutre);
      recommencer.removeEventListener("click", surRecommencer);
      window.removeEventListener("blur", surFlou);
      document.removeEventListener("visibilitychange", surVisibilite);
      cadre.remove();
    },
  };
}
