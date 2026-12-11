#!/bin/sh
# Publish the site: www/ (with the pictures of docs/img) to a directory served by the web server.
#
#     www/deploy.sh HOST:/path/to/site
#
# The version shown on the page, and in its download links, is that of Cargo.toml (its release must
# already have its packages on GitHub). The scripts of www/ (fonts, logo, this one)
# are not sent. Only the pictures the page uses are.
set -eu
dest="${1:?usage: www/deploy.sh HOST:/path/to/site}"
here="$(cd "$(dirname "$0")" && pwd)"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/../Cargo.toml" | head -n 1)"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT

cp "$here/index.html" "$here/style.css" "$here/main.js" "$here/logo.svg" "$here/favicon.svg" "$here/og.png" "$stage/"
cp -R "$here/fonts" "$stage/fonts"
mkdir "$stage/img"
for f in $(grep -o 'img/[A-Za-z0-9._-]*' "$here/index.html" | sort -u); do
    cp "$here/../docs/$f" "$stage/img/"
done
# the version written in the page (badge, download links, package names) becomes that of Cargo.toml
old="$(sed -n 's/.*<span class="version">v\([^<]*\)<.*/\1/p' "$here/index.html" | head -n 1)"
if [ -n "$old" ] && [ "$old" != "$version" ]; then
    sed -i.bak "s/$(printf '%s' "$old" | sed 's/\./\\./g')/$version/g" "$stage/index.html"
    rm "$stage/index.html.bak"
fi
# the packages are made by the release workflow: a version without them yet would give broken links
url="https://github.com/s-brue/brash/releases/download/v$version/brash_${version}_amd64.deb"
if ! curl -fsIL -o /dev/null "$url"; then
    echo "v$version has no packages on GitHub yet ($url): wait for the release workflow" >&2
    exit 1
fi

rsync -rlt --delete --chmod=D755,F644 "$stage/" "$dest/"
echo "published v$version to $dest"
