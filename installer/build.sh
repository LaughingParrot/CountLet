#!/bin/sh
# Makes dist/CountLet.exe, dist/CountLet-Setup.exe and the packed browser extensions. Needs Rust, Python and Inno Setup 6 (CONTRIBUTING.md).
# To sign both, set COUNTLET_SIGN to what signtool needs to find the certificate, such as "/sha1 <thumbprint>" or "/f file.pfx".
# With `program` it makes only the first, with `installer` only the second from the dist/CountLet.exe that is there.
set -e
step="${1:-all}"
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' crates/countlet/Cargo.toml | head -1)
if [ "$step" != installer ]; then
# The licences of the libraries must match what is inside.
python installer/notices.py --check
# Without this, the program would contain the folders of the person who builds it, and so their name.
home=$(cygpath -m "${CARGO_HOME:-$USERPROFILE/.cargo}")
here=$(pwd -W)
hidden=""
for from in "$home/registry/src=lib" "$here=countlet" "$(cygpath -m "$USERPROFILE")=home"; do
  hidden="$hidden\"--remap-path-prefix=$from\",\"--remap-path-prefix=$(echo "${from%=*}" | tr / '\\' | sed 's/\\/\\\\/g')=${from##*=}\","
done
cargo build --release -p countlet --config "target.x86_64-pc-windows-msvc.rustflags=[$hidden\"-Ctarget-feature=+crt-static\"]"
fi
mkdir -p dist
kits="/c/Program Files (x86)/Windows Kits/10/bin"
signtool="${SIGNTOOL:-$(ls -d "$kits"/10.*/x64/signtool.exe 2>/dev/null | tail -1)}"
# With a time stamp, the signature stays valid after the certificate has run out.
stamp="${COUNTLET_STAMP-/tr http://timestamp.digicert.com /td sha256}"
sign() {
  [ -z "$COUNTLET_SIGN" ] || MSYS_NO_PATHCONV=1 "$signtool" sign /q /fd sha256 $COUNTLET_SIGN $stamp /d CountLet "$1"
}
if [ "$step" != installer ]; then
  cp target/release/countlet.exe dist/CountLet.exe
  sign dist/CountLet.exe
fi
[ "$step" != program ] || exit 0
cp THIRD-PARTY-NOTICES.txt LICENSE LICENSE-GPL NOTICE PRIVACY.md dist/
iscc="${ISCC:-$LOCALAPPDATA/Programs/Inno Setup 6/ISCC.exe}"
set -- /Qp "/DVersion=$version" '/DExe=..\dist\CountLet.exe'
if [ -n "$COUNTLET_SIGN" ]; then
  # $q is a quotation mark and $f the file, for Inno Setup. The uninstaller is signed too.
  set -- "$@" /DSigned "/Scountlet=\$q$(cygpath -w "$signtool")\$q sign /q /fd sha256 $COUNTLET_SIGN $stamp /d CountLet \$f"
fi
MSYS_NO_PATHCONV=1 "$iscc" "$@" installer/countlet.iss
python installer/extension.py
(cd dist && sha256sum CountLet.exe CountLet-Setup.exe CountLet-Extension-Chrome.zip CountLet-Extension-Firefox.zip > SHA256SUMS.txt)
