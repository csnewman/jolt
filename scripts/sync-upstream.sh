#!/usr/bin/env bash
# Copies the upstream intellij-community files that Jolt bundles verbatim (theme JSON and SVG icons)
# out of the checkout in upstream/intellij-community. Files are read with `git show`, so paths outside
# the sparse checkout work too. Run it again after updating the checkout to pick up upstream changes.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
upstream="$root/upstream/intellij-community"

if [[ ! -d "$upstream/.git" ]]; then
  echo "error: $upstream is missing; clone it first (see docs/architecture.md)" >&2
  exit 1
fi

copy() { # copy <upstream path> <destination>; fails if the file does not exist upstream
  mkdir -p "$(dirname "$2")"
  git -C "$upstream" show "HEAD:$1" > "$2"
}

copy_if_present() {
  if git -C "$upstream" cat-file -e "HEAD:$1" 2>/dev/null; then copy "$1" "$2"; fi
}

# Themes: the New UI and Islands chains, light and dark, with the classic parents they inherit from.
themes_dst="$root/crates/jolt-theme/themes"
rm -rf "$themes_dst" && mkdir -p "$themes_dst"
for path in \
  platform/platform-resources/src/themes/darcula.theme.json \
  platform/platform-resources/src/themes/intellijlaf.theme.json \
  platform/platform-resources/src/themes/expUI/expUI_dark.theme.json \
  platform/platform-resources/src/themes/expUI/expUI_light.theme.json \
  platform/platform-resources/src/themes/expUI/expUI_light_with_light_header.theme.json \
  platform/platform-resources/src/themes/islands/ManyIslandsDark.theme.json \
  platform/platform-resources/src/themes/islands/ManyIslandsLight.theme.json
do
  copy "$path" "$themes_dst/$(basename "$path")"
done

# Icons listed in crates/jolt-icons/icons.txt, each with its _dark variant.
icons_dst="$root/crates/jolt-icons/icons"
rm -rf "$icons_dst" && mkdir -p "$icons_dst"
grep -v -e '^#' -e '^\s*$' "$root/crates/jolt-icons/icons.txt" | while read -r path; do
  rel="${path#*/icons/src/}"
  [[ "$rel" == "$path" ]] && rel="${path#*/icons/}"
  copy "$path" "$icons_dst/$rel"
  copy_if_present "${path%.svg}_dark.svg" "$icons_dst/${rel%.svg}_dark.svg"
done

commit="$(git -C "$upstream" rev-parse HEAD)"
echo "$commit" > "$root/upstream.lock"
echo "synced themes and $(find "$icons_dst" -name '*.svg' | wc -l | tr -d ' ') icon files from intellij-community $commit"
