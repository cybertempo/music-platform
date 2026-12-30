#!/bin/sh
# Local build only. The staging directory contains static files and headers.
set -eu
cd "$(dirname "$0")"
flutter pub get --offline --enforce-lockfile
flutter build web --release --no-pub --no-source-maps --no-web-resources-cdn --no-wasm-dry-run
stage=$(mktemp -d build/vercel-demo.XXXXXX)
mkdir "$stage/public"
cp vercel.json "$stage/"
cp -R build/web/assets build/web/canvaskit build/web/index.html build/web/main.dart.js build/web/flutter_bootstrap.js build/web/version.json "$stage/public/"
find "$stage/public" -name '*.map' -type f -delete
echo "Static demo ready in $stage"
