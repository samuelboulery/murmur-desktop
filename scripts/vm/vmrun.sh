#!/bin/bash
# usage: vmrun.sh <fichier.cmd local> : pousse le script dans la VM sous son propre nom et l'exécute (compte SYSTEM)
set -euo pipefail
nom=$(basename "$1")
perl -pe 's/\r?\n/\r\n/' "$1" | utmctl file push Windows "C:\\klythi-test\\$nom"
utmctl exec Windows --cmd cmd.exe /c "C:\\klythi-test\\$nom"
