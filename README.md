# Klythi

Dictée et comptes rendus de réunion, en local, pour Windows et macOS. Une seule
application Tauri (Rust et React) pour les deux systèmes.

Klythi est un fork de [Handy](https://github.com/cjpais/Handy) (licence MIT, voir
[LICENSE](LICENSE)).

## Où regarder

| Sujet                                             | Fichier                                      |
| ------------------------------------------------- | -------------------------------------------- |
| Règles du dépôt, commandes de contrôle            | [AGENTS.md](AGENTS.md)                       |
| Commandes et événements entre Rust et l'interface | [docs/contrat.md](docs/contrat.md)           |
| Design, jetons, primitives                        | [docs/interface.md](docs/interface.md)       |
| Compilation                                       | [BUILD.md](BUILD.md)                         |
| Essais dans la VM Windows                         | [scripts/vm/README.md](scripts/vm/README.md) |

## Structure

```
crates/klythi-core    logique pure, format de la bibliothèque
crates/klythi-voix    binaire d'aide : séparation des voix (sherpa-onnx)
src-tauri             commandes, plateforme, fenêtres, modèle de texte
src                   interface React
```

## Contrôles

```
pnpm install --frozen-lockfile
pnpm exec tsc --noEmit && pnpm lint && pnpm check:da && pnpm check:translations
pnpm test:ui
cd crates/klythi-core && cargo test
cd src-tauri && cargo test --lib && cargo clippy -- -D warnings
```
