#!/usr/bin/env bash
set -euo pipefail
: "${APPLE_DEVELOPMENT_TEAM:?Missing team}" "${IOS_APP_PROFILE:?Missing app profile}" "${IOS_SHARE_PROFILE:?Missing extension profile}" "${APPLE_CERTIFICATE:?Missing certificate}" "${APPLE_CERTIFICATE_PASSWORD:?Missing certificate password}"
umask 077
profile_dir="$HOME/Library/MobileDevice/Provisioning Profiles"
mkdir -p "$profile_dir"
install_profile() {
  local data="$1" raw="$RUNNER_TEMP/$2.mobileprovision" plist="$RUNNER_TEMP/$2.plist"
  printf '%s' "$data" | base64 -D > "$raw"
  security cms -D -i "$raw" > "$plist"
  local uuid
  uuid=$(/usr/libexec/PlistBuddy -c 'Print UUID' "$plist")
  cp "$raw" "$profile_dir/$uuid.mobileprovision"
  /usr/libexec/PlistBuddy -c 'Print Name' "$plist"
}
APP_PROFILE_NAME=$(install_profile "$IOS_APP_PROFILE" app)
SHARE_PROFILE_NAME=$(install_profile "$IOS_SHARE_PROFILE" share)
export APP_PROFILE_NAME SHARE_PROFILE_NAME
export IOS_CERTIFICATE="$APPLE_CERTIFICATE" IOS_CERTIFICATE_PASSWORD="$APPLE_CERTIFICATE_PASSWORD"
ruby -ryaml -e '
 file="src-tauri/gen/apple/project.yml"
 project=YAML.load_file(file, aliases: true)
 project.fetch("targets").each_value do |t|
   base=t.fetch("settings").fetch("base")
   base.merge!({"CODE_SIGN_STYLE"=>"Manual","CODE_SIGN_IDENTITY"=>"Apple Distribution","DEVELOPMENT_TEAM"=>ENV.fetch("APPLE_DEVELOPMENT_TEAM"),"PROVISIONING_PROFILE_SPECIFIER"=>ENV.fetch(t["type"]=="app-extension" ? "SHARE_PROFILE_NAME" : "APP_PROFILE_NAME")})
 end
 File.write(file,YAML.dump(project))'
(cd src-tauri/gen/apple && xcodegen generate)
npm run tauri -- ios build --ci --target aarch64 --export-method release-testing
