// Klythi, site web : navigation, en-tête, apparitions au défilement,
// section courante, copie des commandes et montage des démos.
// Sans JS, la page reste entière : tout est visible, la nav s'affiche à plat.

const racine = document.documentElement;
racine.classList.add("js");

const mqReduit = window.matchMedia("(prefers-reduced-motion: reduce)");
const avecObservateur = "IntersectionObserver" in window;

/* ------------------------------------------------------------------ macOS */
// Le raccourci du héros devient Option+Espace sur Mac.
function surMac() {
  const plateforme =
    navigator.userAgentData?.platform || navigator.platform || "";
  return /mac/i.test(plateforme);
}
if (surMac()) {
  document.querySelectorAll("[data-touche-mod]").forEach((touche) => {
    touche.textContent = "Option";
  });
}

/* -------------------------------------------------------- Onglet caché */
document.addEventListener("visibilitychange", () => {
  racine.classList.toggle("onglet-cache", document.hidden);
});

/* ------------------------------------------------------------ Nav mobile */
function initialiserNav() {
  const bouton = document.querySelector(".nav__bouton");
  const panneau = document.getElementById("nav-panneau");
  const nav = document.querySelector(".nav");
  if (!bouton || !panneau || !nav) return;

  bouton.hidden = false;
  const estOuvert = () => bouton.getAttribute("aria-expanded") === "true";

  function basculer(ouvrir, rendreFocus = false) {
    bouton.setAttribute("aria-expanded", String(ouvrir));
    bouton.setAttribute("aria-label", ouvrir ? "Fermer le menu" : "Ouvrir le menu");
    panneau.classList.toggle("est-ouvert", ouvrir);
    if (!ouvrir && rendreFocus) bouton.focus();
  }

  bouton.addEventListener("click", () => basculer(!estOuvert()));
  panneau.addEventListener("click", (evenement) => {
    if (evenement.target.closest("a")) basculer(false);
  });
  document.addEventListener("keydown", (evenement) => {
    if (evenement.key === "Escape" && estOuvert()) basculer(false, true);
  });
  document.addEventListener("click", (evenement) => {
    if (estOuvert() && !nav.contains(evenement.target)) basculer(false);
  });
  // Le focus quitte le menu (Tab après le dernier lien) : on le referme.
  nav.addEventListener("focusout", (evenement) => {
    if (estOuvert() && evenement.relatedTarget && !nav.contains(evenement.relatedTarget)) {
      basculer(false);
    }
  });
  window.matchMedia("(min-width: 860px)").addEventListener("change", () => basculer(false));
}

/* -------------------------------------------------- En-tête compacté */
function initialiserEntete() {
  const entete = document.getElementById("entete");
  if (!entete) return;
  let enAttente = false;
  const mettreAJour = () => {
    entete.classList.toggle("est-defile", window.scrollY > 8);
    enAttente = false;
  };
  window.addEventListener(
    "scroll",
    () => {
      if (!enAttente) {
        enAttente = true;
        window.requestAnimationFrame(mettreAJour);
      }
    },
    { passive: true },
  );
  mettreAJour();

  // Le navigateur ne fait pas défiler un élément déjà à l'écran, même s'il
  // est sous l'en-tête collant : on le dégage pour que le focus reste visible.
  document.addEventListener("focusin", (evenement) => {
    const cible = evenement.target;
    if (!(cible instanceof Element) || entete.contains(cible)) return;
    const bas = entete.getBoundingClientRect().bottom;
    const haut = cible.getBoundingClientRect().top - 8;
    if (haut < bas && cible.getBoundingClientRect().bottom > 0) {
      window.scrollBy({ top: haut - bas, behavior: "auto" });
    }
  });
}

/* --------------------------------------------- Apparitions au défilement */
function initialiserApparitions() {
  const elements = document.querySelectorAll(".apparait");
  if (!avecObservateur) {
    elements.forEach((element) => element.classList.add("est-visible"));
    return;
  }
  const observateur = new IntersectionObserver(
    (entrees) => {
      for (const entree of entrees) {
        if (entree.isIntersecting) {
          entree.target.classList.add("est-visible");
          observateur.unobserve(entree.target);
        }
      }
    },
    { rootMargin: "0px 0px -12% 0px", threshold: 0.15 },
  );
  elements.forEach((element) => observateur.observe(element));
}

/* ---------------------------------------------- Section courante (nav) */
function initialiserSectionCourante() {
  if (!avecObservateur) return;
  const liens = new Map();
  document.querySelectorAll(".nav__lien[href^='#']").forEach((lien) => {
    liens.set(lien.getAttribute("href").slice(1), lien);
  });
  const sections = document.querySelectorAll("main section[id]");
  const visibles = new Set();

  const appliquer = () => {
    // La dernière section, dans l'ordre du document, qui touche la bande.
    let courante = null;
    sections.forEach((section) => {
      if (visibles.has(section.id)) courante = section.id;
    });
    liens.forEach((lien, id) => {
      if (id === courante) lien.setAttribute("aria-current", "true");
      else lien.removeAttribute("aria-current");
    });
  };

  const observateur = new IntersectionObserver(
    (entrees) => {
      for (const entree of entrees) {
        if (entree.isIntersecting) visibles.add(entree.target.id);
        else visibles.delete(entree.target.id);
      }
      appliquer();
    },
    { rootMargin: "-40% 0px -55% 0px" },
  );
  sections.forEach((section) => observateur.observe(section));
}

/* ------------------------------------------------ Schéma : en vue ou non */
function initialiserSchema() {
  const schema = document.querySelector(".schema");
  if (!schema) return;
  if (!avecObservateur) {
    schema.classList.add("en-vue");
    return;
  }
  new IntersectionObserver((entrees) => {
    for (const entree of entrees) {
      schema.classList.toggle("en-vue", entree.isIntersecting);
    }
  }).observe(schema);
}

/* -------------------------------------------------- Copier les commandes */
function initialiserCopie() {
  if (!navigator.clipboard?.writeText) return;
  const annonce = document.getElementById("annonce-copie");
  document.querySelectorAll("[data-copier]").forEach((bouton) => {
    const cible = document.getElementById(bouton.dataset.copier);
    if (!cible) return;
    const libelle = bouton.textContent;
    let minuteur = 0;
    bouton.hidden = false;
    bouton.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(cible.textContent.trim());
        bouton.textContent = "Commandes copiées";
        if (annonce) {
          annonce.textContent = "";
          window.setTimeout(() => {
            annonce.textContent = "Commandes copiées";
          }, 50);
        }
        window.clearTimeout(minuteur);
        minuteur = window.setTimeout(() => {
          bouton.textContent = libelle;
        }, 2400);
      } catch (erreur) {
        console.warn("Copie impossible.", erreur);
      }
    });
  });
}

/* ------------------------------------------------------------ Démos
   Contrat : js/demos/<nom>.js exporte mount(root, { reducedMotion })
   et renvoie { destroy() }. Monté quand le conteneur approche ; démonté
   puis remonté quand prefers-reduced-motion change. */
const demosMontees = new Map(); // root -> { module, instance }
const demosEnCours = new WeakSet();

function signalerEchec(root, nom, erreur) {
  console.warn(`Démo « ${nom} » indisponible : le contenu de repli reste affiché.`, erreur);
  root.replaceChildren();
  root.closest(".demo-cadre")?.classList.add("est-en-echec");
}

function lancer(root, module) {
  const nom = root.dataset.demo;
  try {
    if (typeof module.mount !== "function") throw new Error("mount() absent");
    const instance = module.mount(root, { reducedMotion: mqReduit.matches });
    demosMontees.set(root, { module, instance });
    const cadre = root.closest(".demo-cadre");
    cadre?.classList.remove("est-en-echec");
    cadre?.classList.add("est-montee");
  } catch (erreur) {
    demosMontees.delete(root);
    signalerEchec(root, nom, erreur);
  }
}

async function monter(root) {
  if (demosMontees.has(root) || demosEnCours.has(root)) return;
  const nom = root.dataset.demo;
  if (!/^[a-z0-9-]+$/.test(nom || "")) return;
  demosEnCours.add(root);
  try {
    const module = await import(`./demos/${nom}.js`);
    lancer(root, module);
  } catch (erreur) {
    signalerEchec(root, nom, erreur);
  } finally {
    demosEnCours.delete(root);
  }
}

function remonterTout() {
  for (const [root, { module, instance }] of [...demosMontees]) {
    try {
      instance?.destroy?.();
    } catch (erreur) {
      console.warn(`Démo « ${root.dataset.demo} » : destroy() a échoué.`, erreur);
    }
    demosMontees.delete(root);
    root.replaceChildren();
    lancer(root, module);
  }
}

function initialiserDemos() {
  const conteneurs = document.querySelectorAll(".demo[data-demo]");
  if (!avecObservateur) {
    conteneurs.forEach((root) => monter(root));
  } else {
    const observateur = new IntersectionObserver(
      (entrees) => {
        for (const entree of entrees) {
          if (entree.isIntersecting) {
            observateur.unobserve(entree.target);
            monter(entree.target);
          }
        }
      },
      { rootMargin: "200px 0px" },
    );
    conteneurs.forEach((root) => observateur.observe(root));
  }
  // Au clavier, le focus saute d'un élément à l'autre sans faire défiler
  // devant les démos : à la première tabulation, on les monte toutes pour
  // qu'aucune ne soit sautée.
  const toutMonter = (evenement) => {
    if (evenement.key !== "Tab") return;
    document.removeEventListener("keydown", toutMonter);
    conteneurs.forEach((root) => monter(root));
  };
  document.addEventListener("keydown", toutMonter);
  mqReduit.addEventListener("change", remonterTout);
}

initialiserNav();
initialiserEntete();
initialiserApparitions();
initialiserSectionCourante();
initialiserSchema();
initialiserCopie();
initialiserDemos();
