<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="96" height="96" alt="">
</p>

<h1 align="center">Klythi</h1>

<p align="center">
  Dictée et comptes rendus de réunion, sur votre ordinateur.<br>
  Windows et macOS. Sans compte, sans télémétrie, rien n'est envoyé.
</p>

<p align="center">
  <a href="LICENSE">Licence MIT</a> ·
  <a href="docs/confidentialite.md">Confidentialité</a> ·
  <a href="BUILD.md">Construire</a> ·
  <a href="README.en.md">English</a>
</p>

---

Maintenez un raccourci, parlez, relâchez : le texte s'écrit dans l'app que vous
utilisez. En réunion, l'app enregistre votre micro et le son de la visio,
transcrit, sépare les voix et rédige le compte rendu. La reconnaissance vocale
et le modèle de texte tournent sur la machine, même hors ligne une fois les
modèles téléchargés.

Version 1.0.0, bientôt sur le Microsoft Store.

## Ce que fait l'app

**Dictée.** Ctrl+Espace sous Windows, Option+Espace sous macOS (modifiable).
L'historique garde chaque dictée avec le nom de l'app où elle a été écrite.

**Modes.** Un mode décide de ce que devient la dictée avant d'être collée :
texte brut, texte nettoyé (ponctuation remise, hésitations retirées), note
structurée, ou instruction appliquée au texte sélectionné (« plus court »,
« en anglais »). Chaque mode peut avoir son raccourci et s'activer seul quand
une app donnée est au premier plan.

**Réunions.** Deux pistes enregistrées, la vôtre et celle des autres.
L'app peut proposer d'enregistrer dès qu'une app de visio prend le micro. À
l'arrêt, elle transcrit, distingue les personnes, et retient les voix que vous
nommez pour les reconnaître à la réunion suivante. Le compte rendu, les
actions et les réponses aux questions (« qu'a-t-on décidé sur le budget ? »,
posée à une réunion ou à toutes) viennent du modèle de texte local.

**Transcriptions.** Déposez un fichier audio ou vidéo, ou un fichier par
personne à fusionner dans l'ordre du temps. Un éditeur corrige le texte, les
noms et l'horodatage. Export en txt, Markdown, srt, vtt, csv, html, json,
Word, ou selon un modèle de ligne à vous.

## Modèles

Rien n'est livré avec l'installeur : chaque modèle se télécharge une fois,
depuis la rubrique Modèles, puis reste sur l'ordinateur.

| Usage                                    | Modèles proposés                                                           |
| ---------------------------------------- | -------------------------------------------------------------------------- |
| Transcription                            | Parakeet, Whisper, Moonshine, Canary                                       |
| Texte (modes, comptes rendus, questions) | Gemma 4 E2B et E4B, Qwen3 1,7B, via un `llama-server` embarqué ; ou Ollama |
| Voix des réunions                        | pyannote 3.0 (segmentation), CAM++ (empreintes), 36 Mo                     |

Prévoir plusieurs centaines de Mo selon les choix.

## Confidentialité

L'audio, les transcriptions, les comptes rendus et les empreintes vocales
restent dans le dossier de données de l'app. Le réseau ne sert qu'à deux
choses : télécharger un modèle quand vous le demandez (`huggingface.co`,
`blob.handy.computer`), et joindre un serveur Ollama si vous en désignez un
sur une autre machine. Le journal technique ne contient ni texte dicté ni
titre de réunion.

Les empreintes vocales sont des données biométriques : « Oublier », dans
Modèles, les supprime. Prévenez les participants avant d'enregistrer une
réunion. Le détail est dans [docs/confidentialite.md](docs/confidentialite.md).

## Configuration requise

- **Windows 10 ou 11**, x64 ou ARM64. Sur ARM64, la séparation des voix tourne en
  émulation x64.
- **macOS 10.15 ou plus récent**, Apple Silicon. Enregistrer le son des autres
  apps demande macOS 14.6. Il faut autoriser le micro, l'accessibilité (pour
  coller le texte) et l'enregistrement audio du système.

La version macOS n'a pas encore été essayée sur un vrai Mac : les retours sont
bienvenus.

## Construire depuis les sources

Rust stable, Node 24 et pnpm (jamais npm ni yarn).

```bash
pnpm install --frozen-lockfile
pnpm tauri dev
```

Les binaires d'aide (`llama-server`, `klythi-voix`) se préparent avant un
installeur ; prérequis par système, installeurs NSIS et dmg, paquet MSIX du
Store : tout est dans [BUILD.md](BUILD.md).

## Pour contribuer

Commencez par [AGENTS.md](AGENTS.md) : règles du dépôt, structure, commandes
de contrôle à passer avant un commit.

| Sujet                                             | Fichier                                        |
| ------------------------------------------------- | ---------------------------------------------- |
| Commandes et événements entre Rust et l'interface | [docs/contrat.md](docs/contrat.md)             |
| Règles de design, jetons, primitives              | [docs/interface.md](docs/interface.md)         |
| Recette manuelle (micro, visio, vrai PC)          | [docs/recette-tauri.md](docs/recette-tauri.md) |
| Essais dans une VM Windows                        | [scripts/vm/README.md](scripts/vm/README.md)   |
| Publication sur le Microsoft Store                | [docs/store.md](docs/store.md)                 |

```
crates/klythi-core   logique pure : bibliothèque, voix, modes, export
crates/klythi-voix   binaire d'aide pour la séparation des voix (sherpa-onnx)
src-tauri            commandes, plateforme, fenêtres, modèle de texte
src                  interface React et TypeScript
```

L'interface est en français et en anglais. Les commits suivent les préfixes
conventionnels (`feat:`, `fix:`, `docs:`...), en français.

## Crédits et licence

Ce projet est un fork de [Handy](https://github.com/cjpais/Handy), de CJ Pais,
dont il reprend la dictée, la gestion des modèles et les raccourcis globaux.
Il est distribué sous la même [licence MIT](LICENSE).

Il s'appuie notamment sur [Tauri](https://tauri.app),
[llama.cpp](https://github.com/ggml-org/llama.cpp) et
[sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx).
