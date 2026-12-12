# Recette de Klythi (app Tauri, Windows et macOS)

Ce qui reste à essayer à la main : tout ce qui demande un micro, une voix, une
vraie visio ou un vrai PC. Chaque case se coche seule. La première partie dit
ce qui a déjà été vérifié sans micro, pour ne pas le refaire.

État au 27 novembre 2026, branche `murmur`.

## Déjà vérifié sans toi

Sur le Mac, sans lancer l'app :

- 526 tests de l'app, 184 du noyau, 121 de l'interface simulée (Playwright,
  sans fenêtre), règles de design et traductions.

Dans la VM Windows ARM64, son coupé, micro jamais ouvert :

- L'installeur NSIS se construit et s'installe, avec `klythi-voix` et les deux
  builds de `llama-server` dedans.
- La fenêtre sans décoration s'affiche à 1040 × 700, les six rubriques
  s'ouvrent avec les vraies données.
- Choisir un modèle de transcription dans Modèles : le bandeau « aucun modèle »
  de Dictées disparaît.
- Une réunion d'essai à deux voix traitée sans fenêtre (`--process-meeting`) :
  2 voix trouvées, 187 s de son traitées en 27 s.
- « Qui parlait ? » : une voix nommée dans la fiche, retrouvée seule sur une
  seconde réunion (mémoire des voix), listée dans Modèles.
- Modèle de texte embarqué (Qwen3 1,7B) : démarré depuis Modèles, « Essayer »
  répond ; le build ARM64 de llama plante et l'app se replie seule sur le x64.
- Compte rendu « Résumé court » produit dans la fiche, avec les noms des voix.
- Éditeur de transcription ouvert sur la réunion (segments, personnes,
  horodatage).
- Export Word : boîte d'enregistrement de Windows, fichier relu (titre, date,
  participants, compte rendu).
- Transcription d'un fichier depuis l'écran Transcriptions : 50 s de son,
  151 mots, en français.
- Réglages s'affiche avec ses huit sections.
- Panneau : un clic sur l'icône de la zone de notification l'ouvre au-dessus
  d'elle (308 × 434), un second le referme. Son contenu n'a pas pu être
  regardé : les petites fenêtres sont exclues des captures d'écran, exprès.
- Plateforme (`--platform-check`) : app au premier plan, texte sélectionné dans
  le Bloc-notes, repli par le registre pour « qui tient le micro ».

Par la CI du dépôt privé (`construire.yml`, lancé à la main) :

- Les trois installeurs se construisent, sans signature : Windows x64 (33 Mo),
  Windows ARM64 (34 Mo), image disque macOS Apple Silicon (36 Mo). L'ARM64
  de la CI est installé dans la VM depuis le 28 novembre : plateforme, modèle
  de texte et voix y répondent sans fenêtre, les écrans s'affichent. Le x64
  et le dmg n'ont jamais été installés.
- Les récupérer depuis le clone, jusqu'au 11 décembre 2026 (les artefacts
  expirent après 14 jours, puis `gh workflow run construire.yml` les refait) :
  `gh run download 46049905392 -D installeurs` (ARM64 et macOS) et
  `gh run download 46051398862 -D installeurs` (x64).

## La VM est prête

- Klythi est installé et lancé (build fait dans la VM sur le commit `3f0d91f`,
  qui ouvre la fenêtre centrée ; l'installeur de la CI y a été essayé avant), un modèle de transcription
  est choisi, les modèles de voix et Qwen3 sont en place : les quatre cases
  de « Avant de commencer » sont déjà faites dans la VM.
- Le son de la VM est coupé : le rétablir par l'icône du haut-parleur avant
  d'essayer la dictée ou « Écouter ».
- Le micro est autorisé pour les apps de bureau ; l'entrée de la VM est le
  micro du Mac.
- Bureau, dossier `recette-klythi` : le même dialogue de synthèse de 50 s en
  wav, m4a, mp3 et mp4, pour « Transcrire un fichier ».
- Réunions contient deux réunions d'essai (le même dialogue), dont une avec
  compte rendu et une voix nommée : de quoi essayer la fiche, l'éditeur et
  les exports avant d'enregistrer.
- L'ancien Handy ne démarre plus avec la session. Son raccourci reste sur le
  bureau : ne pas le lancer, il prendrait le même raccourci de dictée.

## Avant de commencer

- [ ] Installer `klythi_0.10.2_arm64-setup.exe` (ou x64 selon le PC). Windows
      avertit d'un éditeur inconnu : l'installeur n'est pas signé.
- [ ] Premier lancement : Dictées dit qu'aucun modèle n'est choisi et mène à
      Modèles. Télécharger un modèle de transcription, le choisir.
- [ ] Modèles, « Voix des réunions » : télécharger les deux modèles (36 Mo).
- [ ] Modèles, « Résumé, titre et question » : télécharger Qwen3 1,7B (1,3 Go)
      ou Gemma, « Essayer » répond.

## Dictée

- [ ] Maintenir le raccourci, parler, relâcher : le texte se colle dans l'app
      au premier plan (Bloc-notes, Word, navigateur).
- [ ] La fenêtre de dictée (HUD) montre la jauge, le temps, le nom du mode.
- [ ] Pendant une dictée, un clic dans la zone du HUD atteint l'app en dessous.
- [ ] Échap annule sans rien coller.
- [ ] La dictée apparaît dans Dictées, par jour ; recherche, copie, corbeille,
      restauration.
- [ ] « Retraiter » une dictée dans un autre mode.

## Modes

- [ ] Dicter dans « Message », « Courriel », « Note » : le texte est mis en
      forme par le modèle de texte. Sans modèle de texte : texte brut collé.
- [ ] « Mode suivant » au clavier pendant une dictée : la liste des modes
      s'affiche dans le HUD, le mode change.
- [ ] Donner un raccourci à un mode : un appui ouvre une dictée dans ce mode,
      un second la colle. Retirer le raccourci : la touche est rendue.
- [ ] Un raccourci déjà pris est refusé avec un message.
- [ ] Mode par app : un mode lié à une app se choisit seul quand cette app est
      au premier plan.
- [ ] « Donner le contexte au modèle » : texte sélectionné et presse-papiers
      pris en compte (essayer dans Word, Outlook, un navigateur).

## Réunions

- [ ] « Enregistrer une réunion » : la pastille apparaît, le chrono avance, les
      deux niveaux bougent (micro et son des autres).
- [ ] Pause puis reprise : à la réécoute, les deux pistes restent alignées.
- [ ] Repère au clavier (Alt+M) et carnet (Alt+N) pendant l'enregistrement.
      Hors enregistrement, ces touches vont à l'app au premier plan.
- [ ] Une note tapée dans le carnet se retrouve dans la fiche, à sa minute.
- [ ] Arrêt : transcription, voix, compte rendu s'enchaînent ; la pastille
      annonce « prêt » et ouvre la fiche.
- [ ] Avec « enchaîner après l'arrêt » décoché : la réunion attend « à
      transcrire ».
- [ ] Détection : ouvrir une vraie visio (Teams, Zoom, Meet dans un
      navigateur), la pastille propose d'enregistrer. « Toujours » et
      « Jamais » pour cette app sont retenus.
- [ ] Fin d'appel : le compte à rebours s'affiche, « Continuer » le retire.
- [ ] La pastille ne prend pas le focus, ne paraît pas dans un partage
      d'écran, se glisse et s'aimante.
- [ ] Clic sur l'icône de la zone de notification : le panneau s'ouvre à côté.

## Micro et casque Bluetooth (bloquant avant le Store)

Avec un casque Bluetooth (AirPods, Bose, Sony) choisi comme micro, sur
Windows et sur Mac. Le casque passe en mode appel (son mono, voyant ou icône
micro) quand une app ouvre son micro ; il doit en sortir dès que Klythi le
lâche.

- [ ] App lancée, aucune dictée : musique en stéréo, pas d'icône micro
      (macOS : point orange absent ; Windows : pas d'icône micro dans la zone
      de notification).
- [ ] Dictée : le casque passe en mode appel. Relâcher : il revient en
      stéréo en quelques secondes, l'icône micro disparaît.
- [ ] Dix dictées d'affilée, puis attendre une minute : toujours pas de micro.
- [ ] Échap pendant une dictée : le micro se ferme aussi.
- [ ] Dictée sans permission micro (macOS : la retirer dans Réglages
      Système) : l'erreur s'affiche, le micro ne reste pas ouvert.
- [ ] Débrancher ou éteindre le casque pendant une dictée, puis le
      rallumer : pas de micro ouvert après la dictée.
- [ ] Réglages, liste des micros ouverte : le casque reste en stéréo.
- [ ] Réunion : pause, le micro se ferme (la piste « Autres » continue) ;
      reprise, il se rouvre ; arrêt, il se ferme.
- [ ] macOS : réunion avec micro désactivé (piste « Autres » seule) : le
      casque reste en stéréo.

## Voix

- [ ] Réunion réelle à plusieurs : « Qui parlait ? » propose les voix, le
      bouton « Écouter » fait entendre la bonne personne.
- [ ] Nommer une personne, puis une autre réunion avec elle : son nom revient.
- [ ] Modèles : « Oublier » une personne, la réunion suivante la numérote.
- [ ] Les coupes aux changements de voix ne rognent pas de mot.

## Compte rendu, titre, questions

- [ ] Compte rendu par Qwen3, puis par Gemma : comparer sur une vraie réunion.
- [ ] Chaque gabarit (résumé court, compte rendu et actions, point d'équipe,
      entretien, cours, instructions à moi).
- [ ] Actions à cocher dans la fiche.
- [ ] Titre automatique (menu « Plus »).
- [ ] Question sur une réunion ; question à toutes les réunions, avec les
      passages cités qui ouvrent la bonne réunion.

## Transcriptions et fichiers

- [ ] « Transcrire un fichier » et glisser-déposer : audio (wav, m4a, mp3) et
      vidéo. Progression, annulation.
- [ ] Plusieurs fichiers : « un projet par fichier » ou « pistes d'un même
      projet ».
- [ ] Langue des fichiers forcée dans Réglages : la sortie la respecte.
- [ ] Changer de modèle pendant un fichier : refusé avec un message.
- [ ] Éditeur : corriger un segment, Entrée scinde, fusionner, changer la
      personne, favori, recherche et remplacer, Ctrl+Z annule.
- [ ] Lecture : clic sur un horodatage, vitesses, suivi.
- [ ] Lecture d'un média rangé hors du dossier de Klythi (Bureau, autre
      disque, nom avec accents et espaces) et réécoute des deux pistes d'une
      réunion : l'interface ne lit que les pistes que l'app lui a nommées.
- [ ] Les neuf exports ; « Écrire à côté du média » deux fois de suite donne
      « nom-2 » sans écraser.
- [ ] Réglages, remplacements : importer un fichier exporté par le Mac,
      exporter, réimporter.

## Installeur et systèmes

- [ ] Installeur x64 sur un PC Intel ou AMD (jamais essayé sur une vraie
      machine x64).
- [ ] Version macOS (« Klythi », à côté de l'app Swift murmur sans la toucher) :
      elle s'ouvre et affiche les écrans.
- [ ] macOS, permissions : micro, accessibilité (collage, texte sélectionné)
      et enregistrement du son du système (piste « Autres », macOS 14.6 et
      plus) sont demandés au bon moment.
- [ ] macOS, `--platform-check` : app au premier plan (identifiant de
      bundle), texte sélectionné dans Notes, qui tient le micro pendant un
      appel FaceTime (macOS 14.2 et plus).
- [ ] macOS : la pastille ne prend pas le focus ; pastille, carnet et
      panneau n'apparaissent pas dans un partage d'écran.
- [ ] macOS : détection d'une visio (Zoom, Teams, Meet dans Chrome) ; pour
      Safari, la capture du micro passe par un processus WebKit, à vérifier.

## Écarts connus avec l'app Mac

- « Autres » enregistre tout le son du système, pas seulement l'app choisie.
- Micro refusé : l'enregistrement continue sans la piste « Moi », sans écran
  dédié aux permissions.
- Liste des réunions : pas d'étiquettes ; fiche : pas d'envoi vers Rappels, pas
  d'invités ni de titre depuis le calendrier.
- Éditeur : pas de surlignage mot à mot, menu de segment à plat.
- Un raccourci refusé par le système (pris par une autre app) n'est que
  journalisé.
- Le nouveau Teams empaqueté peut échapper au repli par le registre.
- Remis à plus tard, comme convenu : sous-titres en direct, podcast, dossiers
  surveillés, calendrier, traduction, transcription rapide, mode par site.
