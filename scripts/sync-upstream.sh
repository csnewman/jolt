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

# Deletes earlier copies in a destination folder, keeping its README.md.
clear_copies() {
  mkdir -p "$1"
  find "$1" -type f ! -path "$1/README.md" -delete
  find "$1" -mindepth 1 -type d -empty -delete
}

copy_if_present() {
  if git -C "$upstream" cat-file -e "HEAD:$1" 2>/dev/null; then copy "$1" "$2"; fi
}

# Themes: the New UI and Islands chains, light and dark, with the classic parents they inherit from.
themes_dst="$root/crates/jolt-theme/themes"
clear_copies "$themes_dst"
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

# Editor color schemes: the bundled Default and Darcula schemes and the New UI and Islands schemes.
schemes_dst="$root/crates/jolt-theme/schemes"
clear_copies "$schemes_dst"
for path in \
  platform/platform-resources/src/DefaultColorSchemesManager.xml \
  platform/platform-resources/src/themes/expUI/expUI_darkScheme.xml \
  platform/platform-resources/src/themes/expUI/expUI_lightScheme.xml \
  platform/platform-resources/src/themes/islands/IslandSchemeDark.xml
do
  copy "$path" "$schemes_dst/$(basename "$path")"
done

# Icons listed in crates/jolt-icons/icons.txt, each with its _dark variant.
icons_dst="$root/crates/jolt-icons/icons"
clear_copies "$icons_dst"
grep -v -e '^#' -e '^\s*$' "$root/crates/jolt-icons/icons.txt" | while read -r path; do
  rel="${path#*/icons/src/}"
  [[ "$rel" == "$path" ]] && rel="${path#*/icons/}"
  copy "$path" "$icons_dst/$rel"
  copy_if_present "${path%.svg}_dark.svg" "$icons_dst/${rel%.svg}_dark.svg"
done

# Action descriptors: every file with an <actions> section in the platform and in the Git plugin
# (git4idea, whose features Jolt ports), the message bundles that hold their texts, and the keymaps.
# Copied under crates/jolt-actions/upstream/ at their upstream paths.
actions_dst="$root/crates/jolt-actions/upstream"
action_roots="platform plugins/git4idea"
clear_copies "$actions_dst"
descriptors="$(git -C "$upstream" grep -l '<actions' HEAD -- 'platform/*.xml' 'plugins/git4idea/*.xml' | sed 's/^HEAD://' \
  | grep -v -E '/(test|tests|testData|testSrc|testResources|jewel|build)/|Test')"
for path in $descriptors; do
  copy "$path" "$actions_dst/$path"
done
bundles="ActionsBundle $(for path in $descriptors; do git -C "$upstream" show "HEAD:$path"; done \
  | grep -o 'resource-bundle="messages\.[A-Za-z0-9_]*"' | sed 's/.*messages\.\(.*\)"/\1/' | sort -u)"
all_files="$(git -C "$upstream" ls-tree -r HEAD --name-only -- $action_roots)"
for bundle in $bundles; do
  path="$(grep -E "/messages/$bundle\.properties$" <<< "$all_files" | grep -v -E '/(test|testData)/' | head -1)"
  if [[ -n "$path" ]]; then copy "$path" "$actions_dst/$path"; else echo "warning: no bundle $bundle" >&2; fi
done
for keymap in '$default.xml' 'Mac OS X 10.5+.xml'; do
  copy "platform/platform-resources/src/keymaps/$keymap" "$actions_dst/platform/platform-resources/src/keymaps/$keymap"
done
echo "synced $(wc -w <<< "$descriptors" | tr -d ' ') action descriptors and $(wc -w <<< "$bundles" | tr -d ' ') bundles"

# The icons the action descriptors name from AllIcons, which popup menus show: each field's New UI
# icon (the first path AllIcons.java loads), with its _dark variant, and the map from the field to
# the icon in crates/jolt-icons/action-icons.txt.
action_icons="$root/crates/jolt-icons/action-icons.txt"
grep -rhoE 'icon="AllIcons\.[A-Za-z0-9_.]+"' "$actions_dst" | sed 's/^icon="//; s/"$//' | sort -u \
  | python3 -c '
import re, subprocess, sys
source = subprocess.run(["git", "-C", sys.argv[1], "show", "HEAD:platform/util/ui/src/com/intellij/icons/AllIcons.java"],
                        capture_output=True, text=True, check=True).stdout
fields, classes = {}, []
for line in source.splitlines():
    opened = re.search(r"public static final class (\w+)", line)
    if opened:
        classes.append(opened.group(1))
        continue
    field = re.search(r"public static final @NotNull Icon (\w+) = load\(\"([^\"]+)\"", line)
    if field:
        fields[".".join(["AllIcons"] + classes + [field.group(1)])] = field.group(2)
    elif line.strip() == "}" and classes:
        classes.pop()
print("# AllIcons fields the action descriptors name, and their New UI icons (generated by scripts/sync-upstream.sh).")
for reference in sys.stdin.read().split():
    if reference in fields:
        print(f"{reference}={fields[reference]}")
' "$upstream" > "$action_icons"
grep -v '^#' "$action_icons" | cut -d= -f2 | sort -u | while read -r path; do
  copy "platform/icons/src/$path" "$icons_dst/$path"
  copy_if_present "platform/icons/src/${path%.svg}_dark.svg" "$icons_dst/${path%.svg}_dark.svg"
done
echo "synced $(grep -vc '^#' "$action_icons") action icons"

# The message bundles that hold the Settings dialog's page names and descriptions, listed in
# crates/jolt-settings/bundles.txt. Copied under crates/jolt-settings/upstream/ at their upstream paths.
settings_dst="$root/crates/jolt-settings/upstream"
clear_copies "$settings_dst"
# Git's pages come from the git4idea plugin, so its bundles are looked up there too.
settings_files="$(git -C "$upstream" ls-tree -r HEAD --name-only -- platform plugins/git4idea)"
grep -v -e '^#' -e '^\s*$' "$root/crates/jolt-settings/bundles.txt" | while read -r bundle; do
  path="$(grep -E "/messages/$bundle\.properties$" <<< "$settings_files" | grep -v -E '/(test|testData)/' | head -1 || true)"
  if [[ -n "$path" ]]; then copy "$path" "$settings_dst/$path"; else echo "warning: no bundle $bundle" >&2; fi
done
# The settings search's stop words (`SearchableOptionsRegistrarImpl.loadStopWords`).
copy "platform/platform-resources-en/src/search/ignore.txt" "$settings_dst/platform/platform-resources-en/src/search/ignore.txt"

# JetBrains Mono (SIL Open Font License 1.1), every weight, as the editor's font settings offer
# them. OFL.txt and README.md next to the fonts are kept: OFL.txt comes from each font's own
# repository.
fonts_dst="$root/crates/jolt-ui/fonts/jetbrains-mono"
for weight in Thin ThinItalic ExtraLight ExtraLightItalic Light LightItalic Regular Italic Medium MediumItalic \
  SemiBold SemiBoldItalic Bold BoldItalic ExtraBold ExtraBoldItalic; do
  copy "platform/jewel/int-ui/int-ui-standalone/src/main/resources/fonts/jetbrains-mono/JetBrainsMono-$weight.ttf" \
    "$fonts_dst/JetBrainsMono-$weight.ttf"
done

# Inter (SIL Open Font License 1.1), the New UI's UI font: the copy in the JetBrains Runtime that
# IntelliJ renders its UI with (Inter 3.019; jewel's copy in intellij-community is Inter 4, whose
# glyphs and advances differ). The runtime is the one the intellij-community build downloads; build
# it first (see docs/architecture.md). Kept as they are when no build is found.
fonts_dst="$root/crates/jolt-ui/fonts/inter"
jbr_fonts="$(find "$HOME/Library/Caches/JetBrains/MonorepoBazel" "$HOME/.cache/JetBrains/MonorepoBazel" \
  -path '*jbr*/lib/fonts/Inter-Regular.otf' 2>/dev/null | head -1 | xargs -I{} dirname {} 2>/dev/null || true)"
if [[ -n "$jbr_fonts" ]]; then
  for weight in Regular Italic SemiBold SemiBoldItalic; do
    cp "$jbr_fonts/Inter-$weight.otf" "$fonts_dst/Inter-$weight.otf"
  done
else
  echo "no JetBrains Runtime from an intellij-community build found: Inter not updated" >&2
fi

commit="$(git -C "$upstream" rev-parse HEAD)"
echo "$commit" > "$root/upstream.lock"
echo "synced themes and $(find "$icons_dst" -name '*.svg' | wc -l | tr -d ' ') icon files from intellij-community $commit"
