#!/usr/bin/env bash
# Build the Mac App Store edition of Conduit. See docs/app-store.md.
#
#   scripts/build-appstore.sh --local   Sandboxed test build, ad-hoc signed,
#                                       for this Mac only. Opens nowhere else.
#   scripts/build-appstore.sh           Universal release build signed for the
#                                       App Store, packaged as a .pkg to upload
#                                       with Transporter.
#
# Release settings (environment variables, defaults in brackets):
#   APPLE_TEAM_ID                [969ABKM962]
#   APPSTORE_APP_IDENTITY        [Apple Distribution: RazorKode LLC (TEAM)]
#   APPSTORE_INSTALLER_IDENTITY  [3rd Party Mac Developer Installer: RazorKode LLC (TEAM)]
#   APPSTORE_PROFILE             [appstore/Conduit.provisionprofile]
set -euo pipefail

cd "$(dirname "$0")/.."
root="$(pwd)"
export PATH="$HOME/.cargo/bin:$PATH"

bundle_id="$(bun -e 'console.log(require("./src-tauri/tauri.appstore.conf.json").identifier)')"
version="$(bun -e 'console.log(require("./src-tauri/tauri.conf.json").version)')"
out="$root/target/appstore"
mkdir -p "$out"

# Never notarize: the App Store signs and reviews this edition itself.
unset APPLE_ID APPLE_PASSWORD APPLE_API_KEY APPLE_API_ISSUER APPLE_API_KEY_PATH

if [[ "${1:-}" == "--local" ]]; then
  # Ad-hoc signature with the sandbox entitlements, so the sandbox applies
  # exactly as it will in the store build.
  bun run tauri build --debug --bundles app --config src-tauri/tauri.appstore.conf.json
  app="$root/target/debug/bundle/macos/Conduit.app"
  echo
  echo "Entitlements in $app:"
  codesign --display --entitlements - --xml "$app" | plutil -p -
  echo
  echo "Run it with: open \"$app\""
  exit 0
fi

team="${APPLE_TEAM_ID:-969ABKM962}"
app_identity="${APPSTORE_APP_IDENTITY:-Apple Distribution: RazorKode LLC ($team)}"
installer_identity="${APPSTORE_INSTALLER_IDENTITY:-3rd Party Mac Developer Installer: RazorKode LLC ($team)}"
profile="${APPSTORE_PROFILE:-$root/appstore/Conduit.provisionprofile}"

fail() { echo "error: $*" >&2; exit 1; }

[[ -f "$profile" ]] || fail "No provisioning profile at $profile. Download the Mac App Store profile for $bundle_id (docs/app-store.md)."
identities="$(security find-identity -v)"
grep -Fq "\"$app_identity\"" <<< "$identities" || fail "Signing identity not in the keychain: $app_identity"
grep -Fq "\"$installer_identity\"" <<< "$identities" || fail "Installer identity not in the keychain: $installer_identity"
rustup target list --installed | grep -qx x86_64-apple-darwin || rustup target add x86_64-apple-darwin
rustup target list --installed | grep -qx aarch64-apple-darwin || rustup target add aarch64-apple-darwin

# The profile's identifiers have to be in the signature too.
entitlements="$out/Conduit.entitlements"
cp src-tauri/Conduit.appstore.entitlements "$entitlements"
/usr/libexec/PlistBuddy -c "Add :com.apple.application-identifier string $team.$bundle_id" "$entitlements"
/usr/libexec/PlistBuddy -c "Add :com.apple.developer.team-identifier string $team" "$entitlements"

release_config="$out/tauri.release.conf.json"
cat > "$release_config" <<JSON
{
  "bundle": {
    "macOS": {
      "signingIdentity": "$app_identity",
      "entitlements": "$entitlements",
      "files": { "embedded.provisionprofile": "$profile" }
    }
  }
}
JSON

APPLE_SIGNING_IDENTITY="$app_identity" bun run tauri build \
  --target universal-apple-darwin \
  --bundles app \
  --config src-tauri/tauri.appstore.conf.json \
  --config "$release_config"

app="$root/target/universal-apple-darwin/release/bundle/macos/Conduit.app"
codesign --verify --deep --strict --verbose=2 "$app"
codesign --display --entitlements - --xml "$app" | plutil -p - | grep -q "$team.$bundle_id" \
  || fail "The signature is missing the application identifier."

pkg="$out/Conduit-$version.pkg"
rm -f "$pkg"
productbuild --component "$app" /Applications --sign "$installer_identity" "$pkg"
pkgutil --check-signature "$pkg"

echo
echo "Ready to upload: $pkg"
echo "Open Transporter, sign in with your Apple ID, and drag the .pkg in."
