#!/bin/bash 
# This first line must stay.

set -e
cd "$(dirname "$0")"
PROJECT="$(pwd)"
TEMP_DIST="${TMPDIR:-/tmp}/2morse-dist"

echo "Building frontend"
cd "$PROJECT/frontend"
rm -rf "$TEMP_DIST"
trunk build --release --dist "$TEMP_DIST"
rm -rf "$PROJECT/frontend/dist"
mkdir -p "$PROJECT/frontend/dist"
cp -X "$TEMP_DIST"/* "$PROJECT/frontend/dist/"

if [ "$1" != "upload" ]; then
    echo "Start local server with: cd server && cargo run -- serve"
    exit 0
fi

echo "Building server (CPanel)"
cd "$PROJECT/server"
cargo zigbuild --release --target x86_64-unknown-linux-musl

echo "Collecting files"
rm -rf "$PROJECT/upload"
mkdir -p "$PROJECT/upload"
cp -X "$PROJECT/frontend/dist"/* "$PROJECT/upload/"
cp -X "$PROJECT/server/target/x86_64-unknown-linux-musl/release/api" "$PROJECT/upload/api.cgi"
cp -X "$PROJECT/deploy/htaccess" "$PROJECT/upload/.htaccess"
find "$PROJECT/upload" -name "._*" -delete
echo "Done: upload everything inside upload/ (including .htaccess)"
