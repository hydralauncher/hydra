#!/usr/bin/env bash
# Uploads the Decky plugin's Hydra.zip to the builds bucket on Cloudflare R2
# and posts its link to Discord, as publish-builds.sh does for the app.
#
# A build (a pull request, a push to main, a run by hand off main) goes up as
# neo-<milliseconds>-Hydra-Decky-<version>-<commit>.zip: the bucket's
# lifecycle rules expire the neo- prefix (hydra-api infra,
# EXPIRING_BUILD_PREFIXES). A release goes up as
# decky/releases/<version>/Hydra.zip, a prefix that never expires, and as
# decky/latest/Hydra.zip, the link that always installs the newest release
# (no-cache, so the CDN doesn't keep serving the one before).
#
# Environment (release-decky-plugin.yml passes the repository secrets, which
# hydra-api's infra sets in github/neo.ts):
#   S3_ENDPOINT, S3_ACCESS_KEY_ID, S3_SECRET_ACCESS_KEY, S3_BUILDS_BUCKET_NAME,
#   BUILDS_URL      the upload; without them a build isn't uploaded (exit 0)
#                   and a release fails
#   BUILD_WEBHOOK_URL   the Discord webhook; without it no message
#   RELEASE         true for a release
#   VERSION         decky/package.json's version
#   BRANCH_NAME, COMMIT, GITHUB_ACTOR, GITHUB_ACTOR_ID, RUN_URL
#
# Needs the AWS CLI, Python 3 and curl.
#
# Usage: tools/package/publish-decky.sh <Hydra.zip>
set -euo pipefail
zip=${1:?usage: publish-decky.sh <Hydra.zip>}
release=${RELEASE:-false}
: "${VERSION:?VERSION is missing}"

for var in S3_ENDPOINT S3_ACCESS_KEY_ID S3_SECRET_ACCESS_KEY S3_BUILDS_BUCKET_NAME BUILDS_URL; do
  if [ -z "${!var:-}" ]; then
    if [ "$release" = true ]; then
      echo "::error::$var isn't set, so the release can't be uploaded (hydra-api infra, github/neo.ts)"
      exit 1
    fi
    echo "::notice::$var isn't set, so the plugin wasn't uploaded (hydra-api infra, github/neo.ts)"
    exit 0
  fi
done
if [ ! -f "$zip" ]; then
  echo "::error::no zip at $zip"
  exit 1
fi

export AWS_ACCESS_KEY_ID=$S3_ACCESS_KEY_ID AWS_SECRET_ACCESS_KEY=$S3_SECRET_ACCESS_KEY
export AWS_DEFAULT_REGION=auto
# AWS CLI 2.23+ adds checksum headers to every request by default; R2 doesn't
# need them and has rejected some.
export AWS_REQUEST_CHECKSUM_CALCULATION=WHEN_REQUIRED
export AWS_RESPONSE_CHECKSUM_VALIDATION=WHEN_REQUIRED

base=${BUILDS_URL%/}
upload() {
  echo "uploading $zip as $1"
  aws s3 cp "$zip" "s3://$S3_BUILDS_BUCKET_NAME/$1" \
    --endpoint-url "$S3_ENDPOINT" --only-show-errors "${@:2}"
}

if [ "$release" = true ]; then
  key="decky/releases/$VERSION/Hydra.zip"
  upload "$key"
  upload decky/latest/Hydra.zip --cache-control no-cache
  name="Hydra.zip"
  flavor=release
else
  key="neo-$(date +%s%3N)-Hydra-Decky-$VERSION-${COMMIT:0:9}.zip"
  upload "$key"
  name=${key#neo-*-}
  flavor=production
fi
url="$base/$key"
echo "  $url"

if [ -z "${BUILD_WEBHOOK_URL:-}" ]; then
  echo "BUILD_WEBHOOK_URL isn't set: no Discord message"
  exit 0
fi

payload=$(NAME="$name" URL="$url" FLAVOR="$flavor" python3 - <<'PY'
import json, os

flavor = os.environ["FLAVOR"]
commit = (os.environ.get("COMMIT") or "")[:9]
print(json.dumps({
    "username": "Hydra Builds",
    "embeds": [{
        "title": f"🔥 Nova build do plugin Decky [{flavor.upper()}] (versão {os.environ['VERSION']})",
        "url": os.environ.get("RUN_URL") or None,
        "description": f"{os.environ.get('BRANCH_NAME', '')} · {commit}",
        "color": 5763719,
        "fields": [{
            "name": "⬇️ Decky Loader",
            "value": f"[{os.environ['NAME']}]({os.environ['URL']})",
        }],
        "footer": {
            "text": os.environ.get("GITHUB_ACTOR", ""),
            "icon_url": f"https://avatars.githubusercontent.com/u/{os.environ.get('GITHUB_ACTOR_ID', '0')}",
        },
    }],
}))
PY
)
curl -fsS -X POST -H "Content-Type: application/json" --data "$payload" "$BUILD_WEBHOOK_URL" > /dev/null
echo "posted to Discord"
