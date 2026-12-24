#!/bin/sh
# Installs dist/CountLet-Setup.exe, starts it, installs it again over the running program, and removes it.
# Only on a computer of GitHub: on your own it would replace, and then remove, the CountLet you use.
set -eu
[ "${GITHUB_ACTIONS:-}" = true ] || { echo "This check would remove your own CountLet. It runs on GitHub only." >&2; exit 1; }
cd "$(dirname "$0")/.."
export MSYS_NO_PATHCONV=1
folder="$(cygpath -u "$LOCALAPPDATA")/Programs/CountLet"
app="$folder/CountLet.exe"
menu="$(cygpath -u "$APPDATA")/Microsoft/Windows/Start Menu/Programs/CountLet.lnk"

fail() { echo "FAILED: $*" >&2; exit 1; }
runs() { tasklist /FI "IMAGENAME eq CountLet.exe" /NH | grep -qi countlet; }
# Up to ten seconds for something to become true.
soon() { for _ in $(seq 50); do "$@" && return 0; sleep 0.2; done; return 1; }
stopped() { ! runs; }
removed() { [ ! -e "$app" ] && [ ! -e "$menu" ]; }
install() { ./dist/CountLet-Setup.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART "$@" || fail "the installer ended with $?"; }

install
cmp dist/CountLet.exe "$app" || fail "another program was installed"
[ -e "$menu" ] || fail "not in the Start menu"
for file in LICENSE.txt NOTICE.txt PRIVACY.txt THIRD-PARTY-NOTICES.txt; do
    [ -s "$folder/$file" ] || fail "$file is missing"
done
runs && fail "a silent installation started the program"

"$app" &
soon runs || fail "the installed program does not start"
sleep 3
runs || fail "the installed program ended by itself"

install
soon stopped || fail "the old program still runs after an update"

# As CountLet does it by itself.
install /OPENAFTER=1
soon runs || fail "CountLet is not open again after its own update"
sleep 3
runs || fail "the updated program ended by itself"

"$folder/unins000.exe" /VERYSILENT /SUPPRESSMSGBOXES || fail "the removal ended with $?"
soon removed || fail "something stays after the removal"
echo "The installer installs, updates and removes CountLet."
