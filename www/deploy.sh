#!/bin/sh
# Publish the site: www/ (with the pictures of docs/img) to a directory served by the web server.
#
#     www/deploy.sh HOST:/path/to/site
#
# - The version shown on the page, and in its download links, is that of Cargo.toml (its release must
#   already have its packages on GitHub).
# - Only the pictures the page uses are sent. Each animated GIF also goes as a lossless WebP (about
#   40% smaller), made with ImageMagick and kept in ~/.cache/brash-www until the GIF changes.
# - style.css and main.js are asked for with a hash of their contents (?v=...), so the server can
#   let browsers keep them for a long time.
# - changelog.html is made from CHANGELOG.md by build-changelog.py, with the dates of the git tags.
# - The scripts of www/ (fonts, logo, changelog, this one) are not sent.
set -eu
dest="${1:?usage: www/deploy.sh HOST:/path/to/site}"
here="$(cd "$(dirname "$0")" && pwd)"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/../Cargo.toml" | head -n 1)"
cache="${XDG_CACHE_HOME:-$HOME/.cache}/brash-www"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
mkdir -p "$cache"

# the packages are made by the release workflow: a version without them yet would give broken links
url="https://github.com/qtx-es/brash/releases/download/v$version/brash_${version}_amd64.deb"
if ! curl -fsIL -o /dev/null "$url"; then
    echo "v$version has no packages on GitHub yet ($url): wait for the release workflow" >&2
    exit 1
fi

for f in index.html style.css main.js logo.svg favicon.svg apple-touch-icon.png og.png robots.txt sitemap.xml; do
    cp "$here/$f" "$stage/"
done
cp -R "$here/fonts" "$stage/fonts"
python3 "$here/build-changelog.py" "$stage/changelog.html"
mkdir "$stage/img"
for f in $(grep -o 'img/[A-Za-z0-9._-]*' "$here/index.html" | sort -u); do
    case "$f" in
    *.webp)
        gif="$here/../docs/${f%.webp}.gif"
        sum="$(cksum < "$gif" | cut -d' ' -f1)"
        made="$cache/$(basename "${f%.webp}")-$sum.webp"
        if [ ! -f "$made" ]; then
            echo "making $f..."
            magick "$gif" -define webp:lossless=true -define webp:method=6 "$made"
        fi
        cp "$made" "$stage/$f"
        ;;
    *) cp "$here/../docs/$f" "$stage/img/" ;;
    esac
done

edit() { # edit FILE SED-EXPRESSION
    sed -i.bak "$2" "$1" && rm "$1.bak"
}
# the version written in the page (badge, download links, package names) becomes that of Cargo.toml
old="$(sed -n 's/.*<span class="version">v\([^<]*\)<.*/\1/p' "$here/index.html" | head -n 1)"
if [ -n "$old" ] && [ "$old" != "$version" ]; then
    edit "$stage/index.html" "s/$(printf '%s' "$old" | sed 's/\./\\./g')/$version/g"
fi
for page in index.html changelog.html; do
    for f in style.css main.js; do
        edit "$stage/$page" "s#\"$f\"#\"$f?v=$(cksum < "$here/$f" | cut -d' ' -f1)\"#"
    done
done
edit "$stage/sitemap.xml" "s#<lastmod>[^<]*</lastmod>#<lastmod>$(date +%Y-%m-%d)</lastmod>#"

rsync -rlt --delete --chmod=D755,F644 "$stage/" "$dest/"
echo "published v$version to $dest"
