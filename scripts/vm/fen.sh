#!/bin/bash
# usage: fen.sh [x y]... : clique puis rapporte les fenêtres de murmur.exe pendant 3 s
set -euo pipefail
S=$(dirname "$0")
utmctl file push Windows 'C:\murmur-test\fen.ps1' < "$S/fen.ps1"
printf '@echo off\r\ndel C:\\murmur-test\\ui.done 2>nul\r\npowershell -NoProfile -ExecutionPolicy Bypass -File C:\\murmur-test\\fen.ps1 %s\r\necho fini > C:\\murmur-test\\ui.done\r\n' "$*" | utmctl file push Windows 'C:\murmur-test\ui-user.cmd'
utmctl exec Windows --cmd schtasks.exe /create /f /tn murmur-ui /tr 'conhost.exe --headless C:\murmur-test\ui-user.cmd' /sc once /st 23:59 /ru test /it >/dev/null
utmctl exec Windows --cmd schtasks.exe /run /tn murmur-ui >/dev/null
for i in $(seq 1 40); do
  utmctl exec Windows --cmd cmd.exe /c "type C:\murmur-test\ui.done" 2>/dev/null | grep -q fini && break
  perl -e 'select(undef,undef,undef,1)'
done
utmctl file pull Windows 'C:\murmur-test\fen.txt'
