#!/bin/sh
# Runs install.sh and uninstall.sh for real, in a scratch HOME, against a local "release" (a
# directory read with file://): a stand-in `brash` in a tarball with its .sha256.
#
#   sh scripts/test-install.sh
#
# Exits 0 if everything behaved, 1 otherwise.

set -u

here="$(cd "$(dirname "$0")/.." && pwd)"
T="$(mktemp -d)"
trap 'rm -rf "$T"' EXIT INT TERM

fails=0
ok()   { printf '  ok    %s\n' "$1"; }
fail() { printf '  FAIL  %s\n' "$1"; fails=$((fails + 1)); }
check() { # check "what" command...   (passes if the command succeeds)
    what="$1"; shift
    if "$@" >/dev/null 2>&1; then ok "$what"; else fail "$what"; fi
}
refuse() { # refuse "what" command...   (passes if the command fails)
    what="$1"; shift
    if "$@" >/dev/null 2>&1; then fail "$what"; else ok "$what"; fi
}

# the asset install.sh will ask for on this machine
case "$(uname -s)" in
    Linux)  os=unknown-linux-musl ;;
    Darwin) os=apple-darwin ;;
    *) echo "unsupported system"; exit 0 ;;
esac
case "$(uname -m)" in
    x86_64|amd64)  arch=x86_64 ;;
    aarch64|arm64) arch=aarch64 ;;
    *) echo "unsupported processor"; exit 0 ;;
esac
asset="brash-$arch-$os.tar.gz"

if command -v sha256sum >/dev/null 2>&1; then sum() { sha256sum "$1" | cut -d' ' -f1; }
else sum() { shasum -a 256 "$1" | cut -d' ' -f1; }; fi

mkdir -p "$T/pkg" "$T/rel"
cat > "$T/pkg/brash" <<'STUB'
#!/bin/sh
case "$1" in
    --version) echo "brash 9.9.9" ;;
    --dump-config) echo "# stand-in config" ;;
esac
STUB
chmod 755 "$T/pkg/brash"
tar -czf "$T/rel/$asset" -C "$T/pkg" brash
printf '%s  %s\n' "$(sum "$T/rel/$asset")" "$asset" > "$T/rel/$asset.sha256"

# the startup file the installer writes bash's lines to (macOS reads .bash_profile)
if [ "$(uname -s)" = Darwin ]; then BASHRC=.bash_profile; else BASHRC=.bashrc; fi

# a fresh home, with startup files that already have content of their own
newhome() {
    H="$T/home$1"
    rm -rf "$H"
    mkdir -p "$H/bin" "$H/xdg"
    printf 'export BEFORE=1\n' > "$H/$BASHRC"
    printf 'export BEFORE=1\n' > "$H/.zshrc"
}
install() { # install HOME-N args...
    n="$1"; shift
    HOME="$T/home$n" XDG_CONFIG_HOME="$T/home$n/xdg" ZDOTDIR="$T/home$n" BRASH_BASE_URL="file://$T/rel" \
        sh "$here/install.sh" --dir "$T/home$n/bin" "$@"
}
uninstall() {
    n="$1"; shift
    HOME="$T/home$n" XDG_CONFIG_HOME="$T/home$n/xdg" ZDOTDIR="$T/home$n" sh "$here/uninstall.sh" --dir "$T/home$n/bin" "$@"
}

echo "install"
newhome 1
check "installs with a good checksum" install 1 --no-autostart
check "the binary is there and runs" sh -c "[ \"\$('$T/home1/bin/brash' --version)\" = 'brash 9.9.9' ]"
check "the configuration is created" grep -q "stand-in config" "$T/home1/xdg/brash/brash.conf"

newhome 2
cp "$T/rel/$asset.sha256" "$T/rel/$asset.sha256.good"
printf '%064d  %s\n' 0 "$asset" > "$T/rel/$asset.sha256"
refuse "refuses a checksum that does not match" install 2 --no-autostart
check "and installs nothing" sh -c "[ ! -e '$T/home2/bin/brash' ]"

printf 'not a checksum\n' > "$T/rel/$asset.sha256"
refuse "refuses a checksum file that is not one" install 2 --no-autostart

rm -f "$T/rel/$asset.sha256"
refuse "refuses to install when there is no checksum" install 2 --no-autostart
check "and installs nothing (no checksum)" sh -c "[ ! -e '$T/home2/bin/brash' ]"
out="$(install 2 --no-autostart --skip-checksum 2>&1)"
case "$out" in *"Checksum skipped"*) ok "--skip-checksum installs anyway, and says so" ;; *) fail "--skip-checksum installs anyway, and says so" ;; esac
check "the skipped install is there" sh -c "[ -x '$T/home2/bin/brash' ]"
mv "$T/rel/$asset.sha256.good" "$T/rel/$asset.sha256"

echo "autostart and uninstall"
newhome 3
check "adds the lines to the startup files" install 3 --autostart
check "bash startup file has the block" grep -qxF "# >>> brash >>>" "$T/home3/$BASHRC"
check "and its own content is kept" grep -qxF "export BEFORE=1" "$T/home3/$BASHRC"
install 3 --autostart >/dev/null 2>&1
check "twice is the same as once" sh -c "[ \"\$(grep -cxF '# >>> brash >>>' '$T/home3/$BASHRC')\" = 1 ]"
printf 'export AFTER=1\n' >> "$T/home3/$BASHRC"
check "uninstalls" uninstall 3
check "the binary is gone" sh -c "[ ! -e '$T/home3/bin/brash' ]"
check "the block is gone" sh -c "! grep -qF 'brash' '$T/home3/$BASHRC'"
check "what was before and after it stays" sh -c "[ \"\$(cat '$T/home3/$BASHRC')\" = \"\$(printf 'export BEFORE=1\nexport AFTER=1')\" ]"
check "the settings stay without --purge" sh -c "[ -f '$T/home3/xdg/brash/brash.conf' ]"
uninstall 3 --purge >/dev/null 2>&1
check "--purge takes them" sh -c "[ ! -e '$T/home3/xdg/brash' ]"

echo "a block that was not closed"
newhome 4
printf 'export BEFORE=1\n\n# >>> brash >>>\nexec brash\nexport KEEP_ME=1\nexport AND_ME=1\n' > "$T/home4/.bashrc"
cp "$T/home4/.bashrc" "$T/home4/.bashrc.orig"
check "uninstall goes on" uninstall 4
check "the file is left exactly as it was" cmp -s "$T/home4/.bashrc" "$T/home4/.bashrc.orig"
printf 'export BEFORE=1\n# a comment that mentions # >>> brash >>> in passing\nexport KEEP=1\n' > "$T/home4/.bashrc"
cp "$T/home4/.bashrc" "$T/home4/.bashrc.orig"
uninstall 4 >/dev/null 2>&1
check "a line that only mentions the mark is not one" cmp -s "$T/home4/.bashrc" "$T/home4/.bashrc.orig"

echo
if [ "$fails" -eq 0 ]; then echo "all good"; else echo "$fails failed"; exit 1; fi
