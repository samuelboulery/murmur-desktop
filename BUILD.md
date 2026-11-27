# Construire murmur

App Tauri 2 (Rust + React). Gestionnaire de paquets : **pnpm seul**.

## Prérequis

- Rust stable, Node 24, pnpm (version fixée par `packageManager`).
- macOS : Xcode Command Line Tools (`xcode-select --install`).
- Windows : Visual Studio Build Tools 2022 (C++, Windows 11 SDK) et CMake.
  x64 : Vulkan SDK (`winget install KhronosGroup.VulkanSDK`).
  ARM64 : outils ARM64, Clang et Ninja de Visual Studio, voir
  [scripts/vm/README.md](scripts/vm/README.md) (recette complète, variables
  `TRANSCRIBE_CMAKE_ARGS`, `clang-cl`, `MURMUR_VC_REDIST_DIRS`).

## Développer

```bash
pnpm install
pnpm tauri dev
```

## Ressources à préparer avant un installeur

`tauri.conf.json` embarque `src-tauri/resources/**/*`. Chaque cible n'y met que
ce qu'elle livre :

```bash
# llama-server, sous src-tauri/resources/llama/<cible>/ (win-x64, win-arm64, macos-arm64)
node scripts/fetch-sidecars.mjs --target <cible>

# murmur-voix (diarisation), sous src-tauri/resources/voix/
cd crates/murmur-voix && cargo build --release --locked
```

Sous Windows ARM64, `murmur-voix` se construit en x64
(`--target x86_64-pc-windows-msvc`, exécuté émulé) et l'installeur embarque
aussi `llama/win-x64`. Le détail est dans `crates/murmur-voix/README.md`.

## Installeur

```bash
pnpm tauri build --bundles nsis   # Windows
pnpm tauri build --bundles dmg    # macOS
```

Sans signature : sous macOS, signature ad hoc (`signingIdentity: "-"`). Le
modèle `silero-vad` est déjà suivi par git.

## CI

`.github/workflows/construire.yml`, lancé à la main (Actions, « construire »,
choix d'une cible ou de toutes) : Windows x64 (NSIS), Windows ARM64 (NSIS) et
macOS Apple Silicon (dmg), déposés en artefacts du run pendant 14 jours. Le
bundle macOS s'appelle `murmur Tauri` pour ne pas écraser l'app Swift
`murmur.app`.

## Dépannage

- Accessibilité macOS restée cochée après une reconstruction locale (signature
  ad hoc, nouvelle identité de code) :

  ```bash
  osascript -e 'tell application id "fr.murmur.desktop" to quit' || true
  tccutil reset Accessibility fr.murmur.desktop
  ```

  Rouvrir l'app et accorder à nouveau l'accessibilité.

- Windows, erreurs de chemin trop long (`MSB3491`, `FTK1011`, `MSB6003`) : la
  construction passe par une jonction courte sous `%LOCALAPPDATA%\tcs`. Si elle
  est bloquée, raccourcir la cible Cargo : `$env:CARGO_TARGET_DIR = "C:\h"`.
