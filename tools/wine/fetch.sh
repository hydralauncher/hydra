#!/bin/bash
# Downloads every pinned source, checks its hash, and applies our patches.
# Each source becomes a git tree at $SRC/<name>: the tag "pristine" is upstream,
# one commit follows per patch. Edit there, then run export-patches.sh.
#
# A "file" is only downloaded and checked: a finished package that is not part of the runtime.
# A "tool" is unpacked to $LLVM_MINGW. One that is there already must have the same files.
#
# Usage: fetch.sh [name...]
. "$(dirname "$0")/lib.sh"

mkdir -p "$DL" "$SRC"

git_quiet() {
  git -c user.name=hydra -c user.email=hydra@localhost -c commit.gpgsign=false \
      -c core.hooksPath=/dev/null -c advice.detachedHead=false "$@"
}

apply_patches() {
  local name=$1 dir=$SRC/$1 patches=()
  shopt -s nullglob; patches=("$HERE/patches/$name"/*.patch); shopt -u nullglob
  if ((${#patches[@]})); then
    git_quiet -C "$dir" am -q --whitespace=nowarn --committer-date-is-author-date "${patches[@]}" \
      || die "a patch does not apply to $name"
  fi
  patch_id "$name" > "$dir/.git/hydra-patch-id"
}

# Commits of any branch that are not among the exported patches: only this tree has them.
unexported() {
  local name=$1 dir=$SRC/$1 exported
  git -C "$dir" rev-parse -q --verify pristine >/dev/null || { echo "(the tree has no tag \"pristine\")"; return; }
  exported=$(cat "$HERE/patches/$name"/*.patch 2>/dev/null | git patch-id --stable | cut -d' ' -f1)
  git -C "$dir" log -p --no-ext-diff --no-color --full-index --all HEAD --not pristine | git patch-id --stable |
    while read -r id commit; do
      grep -qx "$id" <<<"$exported" || git -C "$dir" log -1 --format='%h %s' "$commit"
    done
}

fetch_tool() {
  local name=$1 file=$2 want=$3 tmp=$BUILD/$1-new
  [ "$(cat "$LLVM_MINGW/.hydra-sha256" 2>/dev/null)" = "$want" ] && return
  rm -rf "$tmp"; mkdir -p "$tmp" "$(dirname "$LLVM_MINGW")"
  tar -xf "$file" -C "$tmp" --strip-components 1
  if [ -e "$LLVM_MINGW" ]; then
    diff -rq --no-dereference "$tmp" "$LLVM_MINGW" >&2 || die "$LLVM_MINGW is not the pinned $name; move it away"
    rm -rf "$tmp"
  else
    mv "$tmp" "$LLVM_MINGW"
  fi
  echo "$want" > "$LLVM_MINGW/.hydra-sha256"
}

fetch_one() {
  local name=$1 kind version url want dir=$SRC/$1 file lost
  kind=$(source_field "$name" 1); version=$(source_field "$name" 3)
  url=$(source_field "$name" 4); want=$(source_field "$name" 5)

  if [ "$kind" = file ] || [ "$kind" = tool ]; then
    file=$DL/${url##*/}
    [ -f "$file" ] || { curl -fsSL -o "$file.part" "$url"; mv "$file.part" "$file"; }
    [ "$(sha256 "$file")" = "$want" ] || die "$file: SHA-256 mismatch"
    [ "$kind" = file ] || fetch_tool "$name" "$file" "$want"
    say "$name $version is ready"; return
  fi

  if [ -f "$dir/.git/hydra-patch-id" ]; then
    [ "$(cat "$dir/.git/hydra-patch-id")" = "$(patch_id "$name")" ] && { say "$name $version is ready"; return; }
    [ -z "$(git -C "$dir" status --porcelain --untracked-files=no)" ] \
      || die "$dir has uncommitted edits; commit and export them, or remove the tree"
    lost=$(unexported "$name")
    [ -z "$lost" ] || die "$dir has commits that are not among the patches; export or bundle them, then remove the tree:
$lost"
  fi
  rm -rf "$dir"

  if [ "$kind" = tar ]; then
    file=$DL/${url##*/}
    [ -f "$file" ] || { curl -fsSL -o "$file.part" "$url"; mv "$file.part" "$file"; }
    [ "$(sha256 "$file")" = "$want" ] || die "$file: SHA-256 mismatch"
    mkdir "$dir"; tar -xf "$file" -C "$dir" --strip-components 1
    git_quiet -C "$dir" init -q
    # The tarball ships generated files that its own .gitignore hides.
    git_quiet -C "$dir" add -A -f
    git_quiet -C "$dir" commit -q -m "$name $version"
  else
    git_quiet init -q "$dir"
    git -C "$dir" remote add origin "$url"
    git -C "$dir" fetch -q --depth 1 origin "$version"
    git_quiet -C "$dir" checkout -q FETCH_HEAD
    git -C "$dir" submodule -q update --init --recursive --depth 1
    [ "$(git_tree_sha256 "$dir")" = "$want" ] || die "$name: tree hash is $(git_tree_sha256 "$dir")"
  fi
  git_quiet -C "$dir" tag pristine
  apply_patches "$name"
  say "$name $version fetched and verified"
}

if (($#)); then names=("$@"); else
  names=(); while read -r n; do names+=("$n"); done < <(awk -F'\t' '$1 !~ /^#/ && NF { print $2 }' "$HERE/sources.tsv")
fi
for n in "${names[@]}"; do fetch_one "$n"; done
