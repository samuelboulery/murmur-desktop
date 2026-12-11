# Envoyer murmur au Microsoft Store

Ce que le dépôt ne peut pas faire à ta place, dans l'ordre. Les règles citées
sont celles des Store Policies 7.20 (en vigueur depuis le 22 octobre 2026) :
<https://learn.microsoft.com/en-us/windows/apps/publish/store-policies>.

## 1. Réserver le nom et recopier l'identité

Partner Center, nouvelle app, réserver « murmur ». Page « Identité du
produit » : recopier `Package/Identity/Name`, `Package/Identity/Publisher` et
`Package/Properties/PublisherDisplayName` dans les variables du dépôt GitHub
(`MSIX_NAME`, `MSIX_PUBLISHER`, `MSIX_PUBLISHER_DISPLAY_NAME`), à la casse
près. Lancer ensuite le workflow « construire » sur « toutes » : les artefacts
`murmur-win-x64-msix` et `murmur-win-arm64-msix` contiennent les deux paquets
à envoyer, dans la même soumission.

## 2. Essayer le paquet avant de l'envoyer

Dans la VM puis sur un PC x64 : installer le MSIX signé d'un certificat
d'essai (voir BUILD.md), passer le Windows App Certification Kit, puis
vérifier ce que le paquet change :

- [ ] les raccourcis globaux, le collage, le son des autres apps ;
- [ ] le modèle de texte démarre (`llama-server`) et les voix (`murmur-voix`) ;
- [ ] « Lancer au démarrage » allume et éteint la tâche de démarrage (Gestionnaire
      des tâches, onglet Démarrage) ;
- [ ] l'icône de la zone de notification et son panneau ;
- [ ] désinstaller efface bien réunions et modèles.

Point à surveiller au WACK : le paquet ARM64 embarque `murmur-voix` et un
`llama-server` en x64, que le test d'architecture peut refuser dans un paquet
ARM. S'il le refuse, n'envoyer que le paquet x64 : Windows 11 ARM l'exécute
en émulation.

## 3. Politique de confidentialité

Obligatoire pour toute app de bureau (règle 10.5.1). Le texte est dans
[confidentialite.md](confidentialite.md), en français et en anglais : le
publier à une adresse stable (le site, ou GitHub Pages) et donner cette
adresse dans Partner Center. Y mettre une adresse de contact.

## 4. Options de soumission

**Justification de `runFullTrust`** (champ des capacités restreintes) :

> murmur is a Win32 desktop app packaged as MSIX. It registers global keyboard
> shortcuts, pastes the dictated text into the foreground application, records
> the system audio output during a meeting (WASAPI loopback) and starts two
> local helper processes bundled in the package (llama-server for text,
> murmur-voix for speaker turns). None of this is available to a sandboxed app.

**Notes pour la certification** :

> murmur needs a microphone. Speech recognition and text models are downloaded
> once from huggingface.co on first use (Models section, several hundred MB),
> then everything runs on the device: no account, no telemetry. To test:
> open Models, download the recommended transcription model, hold Ctrl+Space
> and speak, release to paste the text.

## 5. Déclarations

- **IA générative** (règle 11.16) : le modèle de texte local écrit des
  comptes rendus et répond à des questions. Cocher la déclaration de contenu
  généré par IA, le dire dans la description, et donner un moyen de
  signaler un contenu (l'adresse de contact).
- **Classification d'âge** : remplir le questionnaire IARC (aucun contenu
  sensible, pas d'échange entre utilisateurs, pas d'achat).
- **Dépendance à déclarer en tête de description** (règles 10.2.2 et 10.2.4) :
  les modèles se téléchargent après l'installation.

## 6. Fiche, en français et en anglais

Description courte proposée :

> Dictée et notes de réunion, sur votre ordinateur. Maintenez un raccourci,
> parlez, le texte s'écrit dans l'app que vous utilisez. En réunion, murmur
> enregistre, transcrit, distingue les voix et rédige le compte rendu. Tout
> tourne sur votre machine : pas de compte, rien n'est envoyé. Les modèles
> (plusieurs centaines de Mo) se téléchargent au premier usage. Les réponses
> et les comptes rendus sont écrits par un modèle d'IA local et peuvent
> contenir des erreurs.

> Dictation and meeting notes, on your computer. Hold a shortcut, speak, and
> the text is typed into the app you are using. In a meeting, murmur records,
> transcribes, tells the voices apart and writes the summary. Everything runs
> on your machine: no account, nothing is sent. Models (several hundred MB)
> are downloaded on first use. Answers and summaries are written by a local
> AI model and may contain mistakes.

Au moins une capture d'écran, quatre recommandées : Dictées, une fiche de
réunion avec son compte rendu, Modes, Modèles.

## 7. Ce que le Store ne donne pas

Le paquet signé par Microsoft ne sert qu'à l'installation par le Store. Sur le
dépôt et sur un site, mettre le badge du Store en mode « Direct »
(<https://apps.microsoft.com/badge>) plutôt qu'un fichier : un téléchargement
direct demanderait ton propre certificat de signature.
