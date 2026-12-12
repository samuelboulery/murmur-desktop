#!/bin/bash
# usage: fen.sh [x y]... : clique puis rapporte les fenêtres de klythi.exe pendant 3 s
set -euo pipefail
S=$(dirname "$0")
utmctl file push Windows 'C:\klythi-test\fen.ps1' < "$S/fen.ps1"
printf '@echo off\r\ndel C:\\klythi-test\\ui.done 2>nul\r\npowershell -NoProfile -ExecutionPolicy Bypass -File C:\\klythi-test\\fen.ps1 %s\r\necho fini > C:\\klythi-test\\ui.done\r\n' "$*" | utmctl file push Windows 'C:\klythi-test\ui-user.cmd'
utmctl exec Windows --cmd schtasks.exe /create /f /tn klythi-ui /tr 'conhost.exe --headless C:\klythi-test\ui-user.cmd' /sc once /st 23:59 /ru test /it >/dev/null
utmctl exec Windows --cmd schtasks.exe /run /tn klythi-ui >/dev/null
for i in $(seq 1 40); do
  utmctl exec Windows --cmd cmd.exe /c "type C:\klythi-test\ui.done" 2>/dev/null | grep -q fini && break
  perl -e 'select(undef,undef,undef,1)'
done
utmctl file pull Windows 'C:\klythi-test\fen.txt'
