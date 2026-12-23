#!/bin/sh
# Makes dist/Countlet.exe and dist/Countlet-Setup.exe. Needs Rust, Python and Inno Setup 6 (CONTRIBUTING.md).
# To sign both, set COUNTLET_SIGN to what signtool needs to find the certificate, such as "/sha1 <thumbprint>" or "/f file.pfx".
set -e
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' crates/countlet/Cargo.toml | head -1)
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
mkdir -p dist
kits="/c/Program Files (x86)/Windows Kits/10/bin"
signtool="${SIGNTOOL:-$(ls -d "$kits"/10.*/x64/signtool.exe 2>/dev/null | tail -1)}"
# With a time stamp, the signature stays valid after the certificate has run out.
stamp="${COUNTLET_STAMP-/tr http://timestamp.digicert.com /td sha256}"
sign() {
  [ -z "$COUNTLET_SIGN" ] || MSYS_NO_PATHCONV=1 "$signtool" sign /q /fd sha256 $COUNTLET_SIGN $stamp /d Countlet "$1"
}
cp target/release/countlet.exe dist/Countlet.exe
sign dist/Countlet.exe
cp THIRD-PARTY-NOTICES.txt LICENSE PRIVACY.md dist/
iscc="${ISCC:-$LOCALAPPDATA/Programs/Inno Setup 6/ISCC.exe}"
set -- /Qp "/DVersion=$version" '/DExe=..\dist\Countlet.exe'
if [ -n "$COUNTLET_SIGN" ]; then
  # $q is a quotation mark and $f the file, for Inno Setup. The uninstaller is signed too.
  set -- "$@" /DSigned "/Scountlet=\$q$(cygpath -w "$signtool")\$q sign /q /fd sha256 $COUNTLET_SIGN $stamp /d Countlet \$f"
fi
MSYS_NO_PATHCONV=1 "$iscc" "$@" installer/countlet.iss
(cd dist && sha256sum Countlet.exe Countlet-Setup.exe > SHA256SUMS.txt)
