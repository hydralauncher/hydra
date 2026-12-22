#!/usr/bin/env bash
# Uploads the packages in a folder (the Windows zip, the Linux AppImage and
# deb) to the builds bucket on Cloudflare R2 and posts their links to
# Discord.
#
# Objects are named neo-<milliseconds>-<file>; the bucket's lifecycle rules
# expire the neo- prefix (hydra-api infra, EXPIRING_BUILD_PREFIXES).
#
# Environment (build.yml passes the repository secrets, which hydra-api's
# infra sets in github/neo.ts):
#   S3_ENDPOINT, S3_ACCESS_KEY_ID, S3_SECRET_ACCESS_KEY, S3_BUILDS_BUCKET_NAME,
#   BUILDS_URL      the upload; without them nothing is uploaded (exit 0)
#   BUILD_WEBHOOK_URL   the Discord webhook; without it no message
#   BUILD_FLAVOR    production (per-commit packages) or release (full-release)
#   PR_NUMBER       a pull request's build: neo-pr-<number>.json lists its packages
#                   for the app's Developer settings (neo-main.json on main)
#   BRANCH_NAME, COMMIT, GITHUB_ACTOR, GITHUB_ACTOR_ID, RUN_URL
#
# Needs the AWS CLI, Python 3 and curl.
#
# Usage: tools/package/publish-builds.sh <folder with the packages>
set -euo pipefail
dir=${1:?usage: publish-builds.sh <folder with the packages>}

for var in S3_ENDPOINT S3_ACCESS_KEY_ID S3_SECRET_ACCESS_KEY S3_BUILDS_BUCKET_NAME BUILDS_URL; do
  if [ -z "${!var:-}" ]; then
    echo "::notice::$var isn't set, so the packages weren't uploaded (hydra-api infra, github/neo.ts)"
    exit 0
  fi
done

export AWS_ACCESS_KEY_ID=$S3_ACCESS_KEY_ID AWS_SECRET_ACCESS_KEY=$S3_SECRET_ACCESS_KEY
export AWS_DEFAULT_REGION=auto
# AWS CLI 2.23+ adds checksum headers to every request by default; R2 doesn't
# need them and has rejected some.
export AWS_REQUEST_CHECKSUM_CALCULATION=WHEN_REQUIRED
export AWS_RESPONSE_CHECKSUM_VALIDATION=WHEN_REQUIRED

# anywhere under the folder: an artifact keeps its own folder layout
shopt -s nullglob globstar
files=("$dir"/**/*.zip "$dir"/**/*.AppImage "$dir"/**/*.deb)
if [ ${#files[@]} -eq 0 ]; then
  echo "no packages in $dir" >&2
  exit 1
fi
# all three or none: a missing one means a packaging or artifact problem
for kind in zip AppImage deb; do
  if ! printf '%s\n' "${files[@]}" | grep -q "\.$kind\$"; then
    echo "::error::no .$kind package in $dir"
    exit 1
  fi
done

stamp=$(date +%s%3N)
base=${BUILDS_URL%/}
uploads=$(mktemp)
for file in "${files[@]}"; do
  name=$(basename "$file")
  key="neo-$stamp-$name"
  echo "uploading $name as $key"
  aws s3 cp "$file" "s3://$S3_BUILDS_BUCKET_NAME/$key" \
    --endpoint-url "$S3_ENDPOINT" --only-show-errors
  url="$base/$(python3 -c 'import sys, urllib.parse; print(urllib.parse.quote(sys.argv[1], safe=""))' "$key")"
  echo "  $url"
  printf '%s\t%s\n' "$name" "$url" >> "$uploads"
done

build_id=
if [ -n "${PR_NUMBER:-}" ]; then
  build_id=pr-$PR_NUMBER
elif [ "${GITHUB_REF:-}" = refs/heads/main ] && [ "${BUILD_FLAVOR:-production}" = production ]; then
  build_id=main
fi
if [ -n "$build_id" ]; then
  index=$(mktemp)
  python3 - "$uploads" "$index" "${files[@]}" <<'PY'
import base64, datetime, hashlib, json, os, sys

KINDS = {
    ".zip": ("windows", "zip"),
    ".AppImage": ("linux", "appimage"),
    ".deb": ("linux", "deb"),
}
uploads, index, *paths = sys.argv[1:]
urls = dict(line.rstrip("\n").split("\t") for line in open(uploads, encoding="utf-8"))
files = []
for path in paths:
    platform, kind = KINDS[os.path.splitext(path)[1]]
    with open(path, "rb") as package:
        digest = hashlib.file_digest(package, "sha512").digest()
    files.append({
        "platform": platform,
        "arch": "x64",
        "kind": kind,
        "url": urls[os.path.basename(path)],
        "sha512": base64.b64encode(digest).decode(),
        "size": os.path.getsize(path),
    })
with open(index, "w", encoding="utf-8") as out:
    json.dump({
        "commit": os.environ["COMMIT"],
        "createdAt": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "files": files,
    }, out)
PY
  aws s3 cp "$index" "s3://$S3_BUILDS_BUCKET_NAME/neo-$build_id.json" \
    --endpoint-url "$S3_ENDPOINT" --only-show-errors \
    --content-type application/json --cache-control no-cache
  echo "indexed as neo-$build_id.json"
fi

if [ -z "${BUILD_WEBHOOK_URL:-}" ]; then
  echo "BUILD_WEBHOOK_URL isn't set: no Discord message"
  exit 0
fi

# one message with every package
payload=$(python3 - "$uploads" <<'PY'
import json, os, re, sys

flavor = os.environ.get("BUILD_FLAVOR") or "production"
labels = {".zip": "Windows", ".AppImage": "Linux AppImage", ".deb": "Linux deb"}
fields, version = [], None
for line in open(sys.argv[1], encoding="utf-8"):
    name, url = line.rstrip("\n").split("\t")
    label = next((v for k, v in labels.items() if name.endswith(k)), name)
    fields.append({"name": f"⬇️ {label}", "value": f"[{name}]({url})"})
    # Hydra-Neo-<version>-<commit>-...
    match = re.match(r"Hydra-Neo-([^-]+)-", name)
    version = version or (match and match.group(1))
commit = (os.environ.get("COMMIT") or "")[:9]
print(json.dumps({
    "username": "Hydra Builds",
    "embeds": [{
        "title": f"🔥 Nova build do Hydra [{flavor.upper()}] (versão {version or '?'})",
        "url": os.environ.get("RUN_URL") or None,
        "description": f"{os.environ.get('BRANCH_NAME', '')} · {commit}",
        # green for production, blue otherwise
        "color": 5763719 if flavor in ("production", "release") else 5814783,
        "fields": fields,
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
