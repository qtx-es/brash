#!/bin/sh
# Removes brash for the current user.
#
#   curl -fsSL https://raw.githubusercontent.com/s-brue/brash/main/uninstall.sh | sh
#
# By default the binary goes, and the lines the installer added to your shells' startup files; your settings and history stay, in case you come back.
#
# Options (after `sh -s --` when piping):
#   --purge     also delete ~/.config/brash (brash.conf and your themes) and ~/.brash_history
#   --dir DIR   where the binary is (default: where `brash` is found, or $BRASH_INSTALL_DIR,
#               or ~/.local/bin)
#   -h, --help  this text

set -eu

DIR="${BRASH_INSTALL_DIR:-}"
PURGE=0

say() { printf '%s\n' "$*"; }
die() { printf 'uninstall.sh: %s\n' "$*" >&2; exit 1; }

while [ $# -gt 0 ]; do
    case "$1" in
        --purge) PURGE=1; shift ;;
        --dir) [ $# -ge 2 ] || die "--dir needs a value"; DIR="$2"; shift 2 ;;
        -h|--help) sed -n '2,12p' "$0" 2>/dev/null | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) die "unknown option: $1 (try --help)" ;;
    esac
done

bin=""
if [ -n "$DIR" ]; then
    bin="$DIR/brash"
elif command -v brash >/dev/null 2>&1; then
    bin="$(command -v brash)"
else
    bin="$HOME/.local/bin/brash"
fi

if [ -e "$bin" ]; then
    rm -f "$bin"
    say "Removed $bin"
else
    say "No brash binary at $bin (nothing to remove)."
fi

# the lines the installer added to the shells' startup files
BEGIN_MARK="# >>> brash >>>"
END_MARK="# <<< brash <<<"
config="${XDG_CONFIG_HOME:-$HOME/.config}"
for rc in "$HOME/.bashrc" "$HOME/.bash_profile" "${ZDOTDIR:-$HOME}/.zshrc" "$config/fish/config.fish" \
          "$HOME/.tcshrc" "$HOME/.cshrc" "$config/nushell/config.nu" \
          "$HOME/Library/Application Support/nushell/config.nu" "$HOME/.xonshrc" \
          "$config/elvish/rc.elv" "$config/powershell/Microsoft.PowerShell_profile.ps1"; do
    if [ -f "$rc" ] && grep -qxF "$BEGIN_MARK" "$rc" 2>/dev/null; then
        tmp="$(mktemp)"
        # Only whole lines count as marks. A block that is not closed is not touched: it would
        # take with it everything that follows it in the file.
        if awk -v b="$BEGIN_MARK" -v e="$END_MARK" '
            $0 == b { if (n > 0 && out[n - 1] == "") n--; skip = 1 }   # and the blank line before it
            !skip { out[n++] = $0 }
            $0 == e { skip = 0 }
            END { if (skip) exit 3; for (i = 0; i < n; i++) print out[i] }
        ' "$rc" > "$tmp"; then
            cat "$tmp" > "$rc"   # keeps the file's permissions and links
            say "Removed the brash lines from $rc"
        else
            say "Left $rc as it is: it has \"$BEGIN_MARK\" but no \"$END_MARK\" after it. Delete the lines the installer added by hand."
        fi
        rm -f "$tmp"
    fi
done

conf_dir="${XDG_CONFIG_HOME:-$HOME/.config}/brash"
if [ "$PURGE" = 1 ]; then
    rm -rf "$conf_dir"
    rm -f "$HOME/.brash_history"
    say "Removed $conf_dir and ~/.brash_history"
else
    [ -d "$conf_dir" ] && say "Kept $conf_dir and ~/.brash_history (add --purge to delete them)."
fi
say "Done."
