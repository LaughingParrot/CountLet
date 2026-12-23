#!/bin/sh
# Makes dist/Countlet.exe and dist/Countlet-Setup.exe. Needs Rust, Python and Inno Setup 6 (docs/INSTALLED-TOOLS.md).
set -e
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' crates/countlet/Cargo.toml | head -1)
# The licences of the libraries must match what is inside.
python installer/notices.py --check
cargo build --release -p countlet
mkdir -p dist
cp target/release/countlet.exe dist/Countlet.exe
cp THIRD-PARTY-NOTICES.txt dist/
iscc="${ISCC:-$LOCALAPPDATA/Programs/Inno Setup 6/ISCC.exe}"
MSYS_NO_PATHCONV=1 "$iscc" /Qp "/DVersion=$version" installer/countlet.iss
