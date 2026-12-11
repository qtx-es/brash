#!/bin/sh
# Publish the site: www/ (with the pictures of docs/img) to a directory served by the web server.
#
#     www/deploy.sh HOST:/path/to/site
#
# The version shown on the page is that of Cargo.toml. The scripts of www/ (fonts, logo, this one)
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
sed -i.bak "s#<span class=\"version\">v[^<]*</span>#<span class=\"version\">v$version</span>#" "$stage/index.html"
rm "$stage/index.html.bak"

rsync -rlt --delete --chmod=D755,F644 "$stage/" "$dest/"
echo "published v$version to $dest"
