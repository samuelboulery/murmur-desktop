// Démo « hero » : animation d'accroche du haut de page.
// Une fausse fenêtre de message, les touches du raccourci, la pastille
// d'écoute : repos, écoute (ambre, onde), la phrase qui s'écrit, collé.
// Boucle de 9 s, en pause hors écran, onglet caché, survol, ou par le bouton
// (WCAG 2.2.2). Mouvement réduit : l'état final, figé, sans boucle.

const CYCLE = 9000;
const T_ECOUTE = 800;
const T_PREMIER_MOT = 900;
const T_DERNIER_MOT = 4300;
const T_RELACHE = 4600;
const T_COLLE = 5100;
const T_SORTIE = 8400;
const PAS_ONDE = 60;
/* Les cinq barres du logo : hauteurs au repos (px, avant l'échelle). */
const BARRES = [24, 40, 56, 40, 24];

/* Première phrase : celle de COPY.md. Les deux autres tournent après. */
const PHRASES = [
  {
    brut: "je vous envoie le compte rendu avant midi",
    propre: "Je vous envoie le compte rendu avant midi.",
  },
  {
    brut: "bonjour paul je vous envoie le devis corrigé avant jeudi",
    propre: "Bonjour Paul, je vous envoie le devis corrigé avant jeudi.",
  },
  {
    brut: "on décale le point d'équipe à quinze heures merci",
    propre: "On décale le point d'équipe à 15 h, merci.",
  },
];

const estMac = () => {
  const p =
    (navigator.userAgentData && navigator.userAgentData.platform) ||
    navigator.platform ||
    "";
  return /mac/i.test(p);
};

/* Hasard reproductible : la même phrase s'écrit toujours au même rythme. */
const hasard = (graine) => {
  let s = graine >>> 0 || 1;
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0;
    return s / 4294967296;
  };
};

const el = (balise, classe, texte) => {
  const n = document.createElement(balise);
  if (classe) n.className = classe;
  if (texte != null) n.textContent = texte;
  return n;
};

const SVG_NS = "http://www.w3.org/2000/svg";
const icone = (d, classe) => {
  const svg = document.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("focusable", "false");
  svg.setAttribute("class", classe);
  const p = document.createElementNS(SVG_NS, "path");
  p.setAttribute("d", d);
  p.setAttribute("fill", "currentColor");
  svg.append(p);
  return svg;
};

export function mount(root, { reducedMotion = false } = {}) {
  const mac = estMac();
  const modif = mac ? "Option" : "Ctrl";

  /* Calendrier des mots de chaque phrase, un mot toutes les 90 à 140 ms
     environ, étalé sur la fenêtre d'écoute. */
  const calendriers = PHRASES.map((ph, i) => {
    const mots = ph.brut.split(" ");
    const r = hasard(17 + i * 31);
    const pas = (T_DERNIER_MOT - T_PREMIER_MOT) / Math.max(1, mots.length - 1);
    return mots.map(
      (_, k) => T_PREMIER_MOT + k * pas + (k ? (r() - 0.5) * pas * 0.5 : 0),
    );
  });

  /* ------------------------------------------------------------------ DOM */
  const cadre = el("div", "d-hero");
  cadre.setAttribute("role", "region");
  cadre.setAttribute(
    "aria-label",
    "Animation : une phrase dictée s'écrit dans un message",
  );
  if (reducedMotion) cadre.classList.add("d-hero--fixe");

  const scene = el("div", "d-hero-scene");
  scene.setAttribute("aria-hidden", "true");

  const touches = el("div", "d-hero-touches touches");
  const toucheModif = el("span", "touche", modif);
  const toucheEspace = el("span", "touche", "Espace");
  touches.append(toucheModif, el("span", "touches__plus", "+"), toucheEspace);

  const fenetre = el("div", "d-hero-fenetre");
  const barre = el("div", "d-hero-barre");
  const ronds = el("span", "d-hero-ronds");
  ronds.append(el("span"), el("span"), el("span"));
  barre.append(ronds, el("span", "d-hero-titre", "Nouveau message"));

  const contenu = el("div", "d-hero-contenu");
  const champ = (libelle, valeur) => {
    const l = el("div", "d-hero-champ");
    l.append(el("span", "d-hero-champ__libelle", libelle), el("span", "", valeur));
    return l;
  };
  const texte = el("p", "d-hero-texte");
  const mots = el("span", "d-hero-mots");
  const curseur = el("span", "d-hero-curseur");
  texte.append(mots, curseur);
  contenu.append(
    champ("À", "Claire"),
    champ("Objet", "Compte rendu de lundi"),
    texte,
  );
  fenetre.append(barre, contenu);

  const pastille = el("div", "d-hero-pastille");
  pastille.dataset.etat = "repos";
  const point = el("span", "pastille-ecoute__point d-hero-point");
  const roue = el("span", "roue d-hero-roue");
  const groupeBarres = el("span", "d-hero-barres");
  const barres = BARRES.map((h, i) => {
    const b = el("span", i === 2 ? "d-hero-barre-onde d-hero-barre-onde--centre" : "d-hero-barre-onde");
    b.style.setProperty("--d-hero-h", String(h));
    b.style.setProperty("--d-hero-niveau", "1");
    groupeBarres.append(b);
    return b;
  });
  const libelle = el("span", "d-hero-libelle", `${modif}+Espace`);
  const duree = el("span", "d-hero-duree pastille-ecoute__duree", "0:00");
  pastille.append(point, roue, groupeBarres, libelle, duree);

  scene.append(touches, fenetre, pastille);

  const lu = el(
    "p",
    "lecteur-seul",
    `Exemple : vous maintenez ${modif}+Espace, vous dites « ${PHRASES[0].propre.replace(/\.$/, "")} », et la phrase s'écrit dans le message.`,
  );

  const pied = el("div", "d-hero-pied");
  const bouton = el("button", "d-hero-pause bouton bouton--doux bouton--compact");
  bouton.type = "button";
  bouton.setAttribute("aria-pressed", "false");
  bouton.setAttribute("aria-label", "Mettre les animations en pause");
  bouton.append(
    icone("M4 2.5h2.5v11H4zM9.5 2.5H12v11H9.5z", "d-hero-icone d-hero-icone--pause"),
    icone("M4.5 2.2v11.6L13.5 8z", "d-hero-icone d-hero-icone--lecture"),
  );
  pied.append(bouton);

  cadre.append(scene, lu);
  if (!reducedMotion) cadre.append(pied);
  root.append(cadre);

  /* --------------------------------------------------------------- État */
  let vue = { phase: "", phrase: -1, nbMots: -1, seconde: -1 };
  let tic = -1;
  const ondes = BARRES.map(() => 0.1);
  let lisse = 0.5;
  const alea = hasard(99);

  const poserNiveaux = (niveaux) => {
    barres.forEach((b, i) => b.style.setProperty("--d-hero-niveau", niveaux[i].toFixed(3)));
  };

  const ecrireMots = (indexPhrase, n) => {
    const liste = PHRASES[indexPhrase].brut.split(" ");
    // On n'ajoute que les mots nouveaux : le dernier arrive en fondu.
    if (n < mots.childElementCount) mots.textContent = "";
    for (let k = mots.childElementCount; k < n; k += 1) {
      const m = el("span", "d-hero-mot", (k ? " " : "") + liste[k]);
      mots.append(m);
    }
  };

  const appliquer = (phase, indexPhrase, t) => {
    const changePhase = phase !== vue.phase || indexPhrase !== vue.phrase;
    if (changePhase) {
      pastille.dataset.etat = phase;
      texte.dataset.etat = phase;
      const enfoncees = phase === "ecoute";
      toucheModif.classList.toggle("est-enfoncee", enfoncees);
      toucheEspace.classList.toggle("est-enfoncee", enfoncees);
      if (phase === "repos") {
        libelle.textContent = `${modif}+Espace`;
        mots.textContent = "";
        poserNiveaux(BARRES.map(() => 1));
      } else if (phase === "ecoute") {
        libelle.textContent = "Écoute…";
        lisse = 0.5;
        ondes.fill(0.1);
        poserNiveaux(ondes);
      } else if (phase === "transcription") {
        libelle.textContent = "Transcription…";
        poserNiveaux(BARRES.map(() => 0.08));
      } else if (phase === "colle" || phase === "sortie") {
        libelle.textContent = "Collé";
        poserNiveaux(BARRES.map(() => 1));
        if (phase === "colle" || vue.phase !== "colle") {
          mots.textContent = "";
          mots.append(el("span", "d-hero-propre", PHRASES[indexPhrase].propre));
        }
      }
      vue.phase = phase;
      vue.phrase = indexPhrase;
    }

    if (phase === "ecoute" || phase === "transcription") {
      const cal = calendriers[indexPhrase];
      let n = 0;
      while (n < cal.length && cal[n] <= t) n += 1;
      if (phase === "transcription") n = cal.length;
      if (n !== vue.nbMots) {
        ecrireMots(indexPhrase, n);
        vue.nbMots = n;
      }
    } else {
      vue.nbMots = -1;
    }

    if (phase === "ecoute") {
      const s = Math.floor((t - T_ECOUTE) / 1000);
      if (s !== vue.seconde) {
        duree.textContent = `0:${String(s).padStart(2, "0")}`;
        vue.seconde = s;
      }
      // L'onde traverse : un niveau entre à droite toutes les 60 ms.
      const k = Math.floor((t - T_ECOUTE) / PAS_ONDE);
      if (k !== tic) {
        const parle = t < T_DERNIER_MOT + 150 && alea() > 0.12;
        const cible = parle ? 0.35 + alea() * 0.65 : 0.05 + alea() * 0.1;
        lisse += (cible - lisse) * 0.6;
        ondes.shift();
        ondes.push(lisse);
        // Les barres extérieures restent un peu plus basses, comme une cloche.
        poserNiveaux(ondes.map((v, i) => v * (i === 2 ? 1 : i === 1 || i === 3 ? 0.92 : 0.8)));
        tic = k;
      }
    } else {
      vue.seconde = -1;
      tic = -1;
    }
  };

  const rendre = (ecoule) => {
    const cycle = Math.floor(ecoule / CYCLE);
    const t = ecoule - cycle * CYCLE;
    const indexPhrase = cycle % PHRASES.length;
    let phase = "repos";
    if (t >= T_SORTIE) phase = "sortie";
    else if (t >= T_COLLE) phase = "colle";
    else if (t >= T_RELACHE) phase = "transcription";
    else if (t >= T_ECOUTE) phase = "ecoute";
    appliquer(phase, indexPhrase, t);
  };

  /* Mouvement réduit : l'état « collé », posé, sans boucle. */
  if (reducedMotion) {
    rendre(6000);
    return {
      destroy() {
        cadre.remove();
      },
    };
  }

  /* ------------------------------------------------------------ Moteur */
  let ecoule = 0;
  let dernier = null;
  let rafId = 0;
  const arrets = { bouton: false, survol: false, horsEcran: true, cache: document.hidden };

  const image = (maintenant) => {
    if (dernier != null) ecoule += Math.min(maintenant - dernier, 100);
    dernier = maintenant;
    rendre(ecoule);
    rafId = requestAnimationFrame(image);
  };

  const majMoteur = () => {
    const tourne = !arrets.bouton && !arrets.survol && !arrets.horsEcran && !arrets.cache;
    cadre.classList.toggle("d-hero--arret", !tourne);
    if (tourne && !rafId) {
      dernier = null;
      rafId = requestAnimationFrame(image);
    } else if (!tourne && rafId) {
      cancelAnimationFrame(rafId);
      rafId = 0;
      dernier = null;
    }
  };

  rendre(0);

  const surBouton = () => {
    arrets.bouton = !arrets.bouton;
    bouton.setAttribute("aria-pressed", String(arrets.bouton));
    // Le même bouton fige aussi ce qui boucle ailleurs : halo, comètes (WCAG 2.2.2).
    document.documentElement.classList.toggle("animations-en-pause", arrets.bouton);
    majMoteur();
  };
  const surEntree = () => {
    arrets.survol = true;
    majMoteur();
  };
  const surSortie = () => {
    arrets.survol = false;
    majMoteur();
  };
  const surVisibilite = () => {
    arrets.cache = document.hidden;
    majMoteur();
  };

  bouton.addEventListener("click", surBouton);
  scene.addEventListener("pointerenter", surEntree);
  scene.addEventListener("pointerleave", surSortie);
  document.addEventListener("visibilitychange", surVisibilite);

  let observateur = null;
  if ("IntersectionObserver" in window) {
    observateur = new IntersectionObserver(
      (entrees) => {
        for (const e of entrees) arrets.horsEcran = !e.isIntersecting;
        majMoteur();
      },
      { threshold: 0.1 },
    );
    observateur.observe(cadre);
  } else {
    arrets.horsEcran = false;
    majMoteur();
  }

  return {
    destroy() {
      if (rafId) cancelAnimationFrame(rafId);
      rafId = 0;
      if (observateur) observateur.disconnect();
      bouton.removeEventListener("click", surBouton);
      scene.removeEventListener("pointerenter", surEntree);
      scene.removeEventListener("pointerleave", surSortie);
      document.removeEventListener("visibilitychange", surVisibilite);
      document.documentElement.classList.remove("animations-en-pause");
      cadre.remove();
    },
  };
}
