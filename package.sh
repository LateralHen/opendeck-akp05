#!/usr/bin/env bash
# Build del plugin per Linux e creazione della cartella .sdPlugin + zip da installare in OpenDeck.
# Con --udev installa anche le regole udev (chiede la password di sudo).
set -euo pipefail
cd "$(dirname "$0")"

id="com.lateralhen.plugins.opendeck-akp05.sdPlugin"

cargo build --release

rm -rf build
mkdir -p "build/$id"
cp -r assets manifest.json "build/$id/"
cp target/release/opendeck-akp05 "build/$id/opendeck-akp05-linux"

(cd build && zip -qr opendeck-akp05.plugin.zip "$id")
echo "Pronto: $(pwd)/build/opendeck-akp05.plugin.zip"

if [[ "${1:-}" == "--udev" ]]; then
    sudo cp 40-opendeck-akp05.rules /etc/udev/rules.d/
    sudo udevadm control --reload-rules
    sudo udevadm trigger
    echo "Regole udev installate: scollega e ricollega l'AKP05"
fi
