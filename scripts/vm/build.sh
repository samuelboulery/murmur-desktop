#!/bin/bash
# usage: build.sh <script .cmd de compilation> : pousse env.cmd et le script, lance dans la session test, attend le code de sortie
set -euo pipefail
S=$(dirname "$0"); nom=$(basename "$1")
perl -pe 's/\r?\n/\r\n/' "$S/env.cmd" | utmctl file push Windows 'C:\murmur-test\env.cmd'
perl -pe 's/\r?\n/\r\n/' "$1" | utmctl file push Windows "C:\\murmur-test\\$nom"
utmctl exec Windows --cmd cmd.exe /c "del C:\murmur-test\build.done" >/dev/null 2>&1 || true
utmctl exec Windows --cmd schtasks.exe /create /f /tn murmur-build /tr "C:\\murmur-test\\$nom" /sc once /st 23:59 /ru test /it >/dev/null
utmctl exec Windows --cmd schtasks.exe /run /tn murmur-build >/dev/null
for i in $(seq 1 400); do
  o=$(utmctl exec Windows --cmd cmd.exe /c "type C:\murmur-test\build.done" 2>/dev/null | tr -d '\r\n ' || true)
  echo "$o" | grep -q -E '^-?[0-9]+$' && break
  sleep 10
done
echo "code de compilation : $o"
utmctl exec Windows --cmd powershell.exe -NoProfile -Command "Get-Content C:\murmur-test\build.log -Tail 6" 2>&1 | cut -c1-220
