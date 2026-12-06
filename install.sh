#!/bin/sh
# Installs the latest release of brash for the current user (Linux, WSL and macOS).
#
#   curl -fsSL https://raw.githubusercontent.com/s-brue/brash/main/install.sh | sh
#
# It downloads a single static binary, checks its checksum, puts it in ~/.local/bin and, if you
# have none yet, creates ~/.config/brash/brash.conf with every option commented out.
# Nothing is installed system-wide and nothing needs root.
#
# It also finds the shells you have (bash, zsh, fish, tcsh/csh, nushell, xonsh, elvish,
# PowerShell) and offers to add, at the end of their
# startup file, the lines that start brash for you (and end that shell when you leave brash).
#
# Options (after `sh -s --` when piping):
#   --version vX.Y.Z   install that release instead of the latest
#   --dir DIR          install the binary in DIR (default: $BRASH_INSTALL_DIR or ~/.local/bin)
#   --no-config        do not create brash.conf
#   --skip-checksum    install without checking the download against its .sha256 (not advised)
#   --autostart        add the lines to the startup file of every shell found, without asking
#   --no-autostart     do not offer to touch any startup file
#   -h, --help         this text

set -eu

REPO="${BRASH_REPO:-s-brue/brash}"
DIR="${BRASH_INSTALL_DIR:-$HOME/.local/bin}"
VERSION="${BRASH_VERSION:-latest}"
WANT_CONFIG=1
VERIFY=1
AUTOSTART=ask   # ask | yes | no

say() { printf '%s\n' "$*"; }
die() { printf 'install.sh: %s\n' "$*" >&2; exit 1; }

usage() { sed -n '2,22p' "$0" 2>/dev/null | sed 's/^# \{0,1\}//'; }

while [ $# -gt 0 ]; do
    case "$1" in
        --version) [ $# -ge 2 ] || die "--version needs a value"; VERSION="$2"; shift 2 ;;
        --dir) [ $# -ge 2 ] || die "--dir needs a value"; DIR="$2"; shift 2 ;;
        --no-config) WANT_CONFIG=0; shift ;;
        --skip-checksum) VERIFY=0; shift ;;
        --autostart) AUTOSTART=yes; shift ;;
        --no-autostart) AUTOSTART=no; shift ;;
        -h|--help) usage; exit 0 ;;
        *) die "unknown option: $1 (try --help)" ;;
    esac
done

# ── what machine is this ────────────────────────────────────────────────────
case "$(uname -s)" in
    Linux)  os=unknown-linux-musl ;;   # also WSL
    Darwin) os=apple-darwin ;;
    *) die "unsupported system: $(uname -s) (brash runs on Linux, WSL and macOS)" ;;
esac
case "$(uname -m)" in
    x86_64|amd64)  arch=x86_64 ;;
    aarch64|arm64) arch=aarch64 ;;
    *) die "unsupported processor: $(uname -m)" ;;
esac
target="$arch-$os"
asset="brash-$target.tar.gz"

if [ -n "${BRASH_BASE_URL:-}" ]; then
    base="$BRASH_BASE_URL"   # a mirror, or a local directory served over http (for testing)
elif [ "$VERSION" = "latest" ]; then
    base="https://github.com/$REPO/releases/latest/download"
else
    case "$VERSION" in v*) ;; *) VERSION="v$VERSION" ;; esac
    base="https://github.com/$REPO/releases/download/$VERSION"
fi

# ── tools ───────────────────────────────────────────────────────────────────
if command -v curl >/dev/null 2>&1; then
    # redirects may only go to https: nothing a server answers can send the download to plain http
    fetch() { curl -fsSL --proto-redir '=https' "$1" -o "$2"; }
elif command -v wget >/dev/null 2>&1; then
    fetch() { wget -q "$1" -O "$2"; }
else
    die "curl or wget is needed"
fi
command -v tar >/dev/null 2>&1 || die "tar is needed"

if command -v sha256sum >/dev/null 2>&1; then
    sha256() { sha256sum "$1" | cut -d' ' -f1; }
elif command -v shasum >/dev/null 2>&1; then
    sha256() { shasum -a 256 "$1" | cut -d' ' -f1; }
else
    sha256() { return 1; }
fi

tmp="$(mktemp -d 2>/dev/null || mktemp -d -t brash)"
trap 'rm -rf "$tmp"' EXIT INT TERM

# ── download and check ──────────────────────────────────────────────────────
say "Downloading brash ($VERSION, $target)..."
fetch "$base/$asset" "$tmp/$asset" || die "could not download $base/$asset (is there a release for $target?)"

# The checksum is not optional: a download that cannot be checked is not installed. (It guards
# against a corrupt or truncated download, and against a mirror that serves something else than
# the release; the checksum itself comes from the same place as the binary.)
if [ "$VERIFY" = 1 ]; then
    fetch "$base/$asset.sha256" "$tmp/$asset.sha256" ||
        die "could not download the checksum $base/$asset.sha256: nothing was installed (--skip-checksum installs without checking)"
    expected="$(cut -d' ' -f1 < "$tmp/$asset.sha256" | tr 'A-F' 'a-f')"
    case "$expected" in
        *[!0-9a-f]*|"") die "the checksum file is not a sha256 sum: nothing was installed" ;;
    esac
    [ "${#expected}" -eq 64 ] || die "the checksum file is not a sha256 sum: nothing was installed"
    actual="$(sha256 "$tmp/$asset" || true)"
    [ -n "$actual" ] || die "no sha256sum or shasum to check the download with: nothing was installed (--skip-checksum installs without checking)"
    [ "$expected" = "$actual" ] || die "checksum mismatch: the download is corrupt, nothing was installed"
    say "Checksum ok."
else
    say "Checksum skipped (--skip-checksum)."
fi

tar -xzf "$tmp/$asset" -C "$tmp" || die "could not unpack $asset"
[ -f "$tmp/brash" ] || die "the archive has no brash binary"

# ── install ─────────────────────────────────────────────────────────────────
mkdir -p "$DIR"
cp "$tmp/brash" "$DIR/brash.new"
chmod 755 "$DIR/brash.new"
mv -f "$DIR/brash.new" "$DIR/brash"
say "Installed $("$DIR/brash" --version) in $DIR/brash"

if [ "$WANT_CONFIG" = 1 ]; then
    conf_dir="${XDG_CONFIG_HOME:-$HOME/.config}/brash"
    conf="$conf_dir/brash.conf"
    if [ -e "$conf" ]; then
        say "Kept your $conf (see the new options with: brash --dump-config)."
    else
        mkdir -p "$conf_dir"
        "$DIR/brash" --dump-config > "$conf"
        say "Created $conf (everything is commented out: edit it to taste)."
    fi
fi

# ── start brash from the shells' startup files (optional) ───────────────────
BEGIN_MARK="# >>> brash >>>"
END_MARK="# <<< brash <<<"

# the startup file of a shell: where an interactive session reads its settings
rc_file() {
    case "$1" in
        bash) if [ "$(uname -s)" = Darwin ]; then echo "$HOME/.bash_profile"; else echo "$HOME/.bashrc"; fi ;;
        zsh)    echo "${ZDOTDIR:-$HOME}/.zshrc" ;;
        fish)   echo "${XDG_CONFIG_HOME:-$HOME/.config}/fish/config.fish" ;;
        tcsh)   echo "$HOME/.tcshrc" ;;
        csh)    echo "$HOME/.cshrc" ;;
        nu)     if [ "$(uname -s)" = Darwin ] && [ -z "${XDG_CONFIG_HOME:-}" ]; then
                    echo "$HOME/Library/Application Support/nushell/config.nu"
                else
                    echo "${XDG_CONFIG_HOME:-$HOME/.config}/nushell/config.nu"
                fi ;;
        xonsh)  echo "$HOME/.xonshrc" ;;
        elvish) echo "${XDG_CONFIG_HOME:-$HOME/.config}/elvish/rc.elv" ;;
        pwsh)   echo "${XDG_CONFIG_HOME:-$HOME/.config}/powershell/Microsoft.PowerShell_profile.ps1" ;;
    esac
}

# the lines that start brash: only in a terminal, not inside brash, and only if it is there
rc_block() {
    bin="$DIR/brash"
    echo "$BEGIN_MARK"
    echo "# Added by the brash installer: start brash, and leave this shell when you leave brash."
    echo "# Remove these lines (or run uninstall.sh) to stop."
    case "$1" in
        bash) cat <<EOF
if [[ \$- == *i* ]] && [ -t 0 ] && [ -t 1 ] && [ -z "\$BRASH" ] && [ -x "$bin" ]; then
    exec "$bin"
fi
EOF
        ;;
        zsh) cat <<EOF
if [[ -o interactive && -t 0 && -t 1 && -z "\$BRASH" && -x "$bin" ]]; then
    exec "$bin"
fi
EOF
        ;;
        fish) cat <<EOF
if status is-interactive; and isatty stdin; and isatty stdout; and test -z "\$BRASH"; and test -x "$bin"
    exec "$bin"
end
EOF
        ;;
        tcsh|csh) cat <<EOF
if (\$?prompt && ! \$?BRASH && -x "$bin") then
    exec "$bin"
endif
EOF
        ;;
        nu) cat <<EOF
if (\$env.BRASH? | is-empty) and (is-terminal --stdin) and (is-terminal --stdout) and ("$bin" | path exists) {
    exec "$bin"
}
EOF
        ;;
        xonsh) cat <<EOF
import os as _os, sys as _sys
if _sys.stdin.isatty() and _sys.stdout.isatty() and not _os.environ.get("BRASH") and _os.access("$bin", _os.X_OK):
    _os.execv("$bin", ["$bin"])
EOF
        ;;
        elvish) cat <<EOF
if (and (not (has-env BRASH)) ?(test -t 0) ?(test -t 1) ?(test -x "$bin")) {
    exec "$bin"
}
EOF
        ;;
        pwsh) cat <<EOF
if (-not \$env:BRASH -and -not [Console]::IsInputRedirected -and -not [Console]::IsOutputRedirected -and (Test-Path "$bin")) {
    & "$bin"
    exit
}
EOF
        ;;
    esac
    echo "$END_MARK"
}

# a yes/no question answered on the terminal, even when this script is piped into sh
have_tty() { (: < /dev/tty > /dev/tty) 2>/dev/null; }

ask() {
    have_tty || return 1
    printf '%s [y/N] ' "$1" > /dev/tty
    read -r answer < /dev/tty || return 1
    case "$answer" in y|Y|yes|YES|s|S|si|SI) return 0 ;; *) return 1 ;; esac
}

add_autostart() {
    shell="$1"
    rc="$(rc_file "$shell")"
    if [ -f "$rc" ] && grep -qF "$BEGIN_MARK" "$rc" 2>/dev/null; then
        say "  $shell: $rc already starts brash."
        return
    fi
    mkdir -p "$(dirname "$rc")"
    { [ -s "$rc" ] && echo; rc_block "$shell"; } >> "$rc"
    say "  $shell: added to $rc"
    ADDED=1
}

ADDED=0
if [ "$AUTOSTART" != no ]; then
    found=""
    for sh_name in bash zsh fish tcsh csh nu xonsh elvish pwsh; do
        # csh is tcsh on macOS and some Linux systems: offer one of them
        [ "$sh_name" = csh ] && command -v tcsh >/dev/null 2>&1 && continue
        command -v "$sh_name" >/dev/null 2>&1 && found="$found $sh_name"
    done
    if [ -n "$found" ]; then
        say ""
        say "Shells found:$found"
        say "brash can start automatically in them: a few lines at the end of the shell's startup"
        say "file run brash instead of the shell, so leaving brash (exit, Ctrl+D) ends the session"
        say "too. (Scripts, scp and ssh commands are not affected.)"
        interactive=0
        [ "$AUTOSTART" = ask ] && have_tty && interactive=1
        for sh_name in $found; do
            if [ "$AUTOSTART" = yes ]; then
                add_autostart "$sh_name"
            elif [ "$interactive" = 1 ]; then
                if ask "Start brash from $sh_name ($(rc_file "$sh_name"))?"; then
                    add_autostart "$sh_name"
                fi
            fi
        done
        if [ "$AUTOSTART" = ask ] && [ "$interactive" = 0 ]; then
            say "(No terminal to ask on: nothing changed. Add --autostart after 'sh -s --' to do it.)"
        fi
        if [ "$ADDED" = 1 ]; then
            say "Open a new terminal to see it. Undo it any time with uninstall.sh, or by deleting the"
            say "lines between \"$BEGIN_MARK\" and \"$END_MARK\"."
        fi
    fi
fi

case ":$PATH:" in
    *":$DIR:"*) ;;
    *) say ""
       say "$DIR is not in your PATH. Add this to your ~/.bashrc, ~/.zshrc or equivalent:"
       say "    export PATH=\"$DIR:\$PATH\"" ;;
esac

say ""
say "Run it with: brash      (guide: https://github.com/$REPO/blob/main/GUIDE.md)"
