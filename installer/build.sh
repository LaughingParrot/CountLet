#!/bin/sh
# Makes dist/Countlet.exe and dist/Countlet-Setup.exe. Needs Rust, Python and Inno Setup 6 (docs/INSTALLED-TOOLS.md).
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
cp target/release/countlet.exe dist/Countlet.exe
cp THIRD-PARTY-NOTICES.txt LICENSE PRIVACY.md dist/
iscc="${ISCC:-$LOCALAPPDATA/Programs/Inno Setup 6/ISCC.exe}"
MSYS_NO_PATHCONV=1 "$iscc" /Qp "/DVersion=$version" installer/countlet.iss
