#!/bin/sh
set -eu

if [ "$#" -gt 1 ]; then
    echo "Usage: $0 [VERSION]" >&2
    exit 2
fi

for tool in cargo python3 dpkg dpkg-deb dpkg-shlibdeps objdump; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "Required tool missing: $tool" >&2
        exit 1
    fi
done

if [ "$(dpkg --print-architecture)" != amd64 ]; then
    echo "Build this package on an amd64 Debian or Ubuntu host." >&2
    exit 1
fi

cd "$(dirname "$0")/../.."
repo_dir=$(pwd)
if [ "$#" -eq 1 ]; then
    version=$1
else
    version=$(cargo metadata --format-version 1 --no-deps --locked | python3 -c '
import json
import sys

packages = json.load(sys.stdin)["packages"]
print(next(package["version"] for package in packages if package["name"] == "plannerslayer"))
')
fi
case "$version" in
    *[!a-zA-Z0-9.+~-]* | "")
        echo "Invalid package version: $version" >&2
        exit 2
        ;;
esac
dpkg --validate-version "$version"

mkdir -p dist
work_dir=$(mktemp -d "$repo_dir/dist/.build-deb.XXXXXXXX")
trap 'rm -rf "$work_dir"' EXIT
trap 'exit 1' HUP INT TERM
package_dir="$work_dir/package"

cargo build --release --locked -p plannerslayer --message-format=json-render-diagnostics > "$work_dir/build.jsonl"
executable=$(python3 -c '
import json, sys
artifacts = (json.loads(line) for line in sys.stdin)
[binary] = [a["executable"] for a in artifacts if a.get("executable") and a["target"]["name"] == "plannerslayer"]
print(binary)
' < "$work_dir/build.jsonl")
if ! LC_ALL=C objdump -f "$executable" | grep -q 'file format elf64-x86-64$'; then
    echo "Expected a Linux amd64 executable. Check the configured Cargo target." >&2
    exit 1
fi

install -D -m 755 "$executable" "$package_dir/usr/bin/plannerslayer"
install -D -m 644 packaging/plannerslayer.png \
    "$package_dir/usr/share/icons/hicolor/256x256/apps/plannerslayer.png"
install -D -m 644 crates/app/assets/fonts/OFL.txt "$package_dir/usr/share/doc/plannerslayer/OFL.txt"
install -d -m 755 "$package_dir/usr/share/applications" "$package_dir/DEBIAN"
sed 's|@BIN@|/usr/bin/plannerslayer|' packaging/plannerslayer.desktop \
    > "$package_dir/usr/share/applications/plannerslayer.desktop"
chmod 644 "$package_dir/usr/share/applications/plannerslayer.desktop"

# dpkg-shlibdeps requires a source control file in its working directory.
mkdir "$work_dir/debian"
cat > "$work_dir/debian/control" <<'CONTROL'
Source: plannerslayer
Maintainer: PLANNERSLAYER contributors <16364801+alissonforatto@users.noreply.github.com>

Package: plannerslayer
Architecture: amd64
Description: Desktop planner for morning plans and end-of-day reviews
CONTROL
shlibs=$(cd "$work_dir" && dpkg-shlibdeps -O -e"$package_dir/usr/bin/plannerslayer")
case "$shlibs" in
    shlibs:Depends=?*) depends=${shlibs#shlibs:Depends=} ;;
    *) echo "Failed to determine shared library dependencies." >&2; exit 1 ;;
esac

# The Vulkan loader and Wayland libraries are opened at runtime.
cat > "$package_dir/DEBIAN/control" <<CONTROL
Package: plannerslayer
Version: $version
Architecture: amd64
Section: office
Priority: optional
Maintainer: PLANNERSLAYER contributors <16364801+alissonforatto@users.noreply.github.com>
Depends: $depends, libvulkan1, libwayland-client0, libwayland-cursor0
Recommends: mesa-vulkan-drivers | vulkan-icd
Homepage: https://github.com/alissonforatto/better-planner-slayer
Description: Desktop planner for morning plans and end-of-day reviews
 Create a daily plan and prepare your end-of-day review for Slack.
CONTROL
chmod 644 "$package_dir/DEBIAN/control"

artifact="plannerslayer-$version-linux-amd64.deb"
dpkg-deb --build --root-owner-group "$package_dir" "$work_dir/$artifact"
mv -f "$work_dir/$artifact" "dist/$artifact"
printf '%s\n' "dist/$artifact"
