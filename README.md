# brash

**A shell wrapper with an inline command bar**, in the style of the Claude Code CLI.
Type in a bar anchored to the bottom of the terminal; command output flows from the top of
the screen downwards and then into the real scrollback. It wraps the shell you already use,
so your aliases and tools keep working.

![brash, with Nerd Font icons in the prompt](docs/img/hero.svg)

* **A bar you can shape**: a line above and below the place you type, plus optional rows
  above and under it, showing the user, host, directory, git state, CPU and memory, the time,
  or the output of your own commands.
* **Four modes**: `full`, `simple`, `minimal` and `empty`, from everything to just the line
  you type on.
* **Themes**: 34 built in (Dracula, Nord, Solarized, Gruvbox, Tokyo Night, Catppuccin...) and
  your own `.theme` files. Prompts carry no color codes; every token has its color in the theme.
* **Prompts with bash syntax** (`\u`, `\h`, `\w`...) plus dozens more tokens: git branch and
  state, ahead/behind, staged/changed/untracked counts, last command time and status, uptime,
  battery, memory, CPU, public/private IP, Python environment, ssh...
* **Readline editing**, history search, tab completion.
* **Click to copy**: a click on the git branch, tag or remote, the directory, the IP addresses
  (and the segments you choose) copies it. `pushd` / `popd` (`+` / `-`) keep a stack of
  directories, and an alias such as `alias cdb='cd ~/repos'` changes brash's directory too.
* **A bar that stays still** (`fixed_bar`, on by default): the mouse wheel scrolls only the
  output, and the bar with its rows above and under it does not move. Text dragged with the mouse is
  selected and copied by brash itself in the terminals that take it (kitty, WezTerm, Alacritty,
  foot, Ghostty, Windows Terminal), even over `ssh`.
* **Real programs just work**: `vim`, `less`, `htop`, `ssh`, REPLs and full-screen apps get
  the terminal.
* **Where a shell is expected**: `brash -c 'cmd'`, scripts, commands on stdin and `-l` login
  shells are handed to the shell it wraps, so `ssh host cmd` works with brash as your login shell.
* **One static binary**, no dependencies, one commented configuration file.

![Modes](docs/img/mode-simple.svg)

## Install

Linux, WSL and macOS (x86-64 and ARM64):

```sh
curl -fsSL https://raw.githubusercontent.com/s-brue/brash/main/install.sh | sh
```

This downloads the latest release (a single static binary), verifies it, installs it in
`~/.local/bin` and creates `~/.config/brash/brash.conf` with every option commented out.
It needs no root. It also finds your shells (bash, zsh, fish, tcsh/csh, nushell, xonsh, elvish, PowerShell) and, if you say yes, adds a few
lines to their startup files so brash starts with the terminal and leaving brash ends the
session; it asks first, and `uninstall.sh` removes those lines.

Then run:

```sh
brash
```

### Uninstall

```sh
curl -fsSL https://raw.githubusercontent.com/s-brue/brash/main/uninstall.sh | sh
```

It removes the binary and the lines the installer added to your shells' startup files. Your settings and history are kept; add `-s -- --purge` after `sh` to delete them as well:

```sh
curl -fsSL https://raw.githubusercontent.com/s-brue/brash/main/uninstall.sh | sh -s -- --purge
```

### From source

```sh
cargo build --release      # target/release/brash
```

## Configure

Everything lives in one file, `~/.config/brash/brash.conf`, and every option in it is
commented out, with examples: uncomment what you want.

```ini
[style]
mode        = "full"            # full, simple, minimal or empty
theme       = "dracula"
bar_command = "❯ "
bar_above_right = "[\g] \b \S \C \U"
```

![Themes: dracula and nord](docs/img/theme-dracula.svg)
![](docs/img/theme-nord.svg)

Quick commands:

```sh
brash --list-themes              # the themes
brash --preview-theme nord       # see one, in its colors
brash --list-prompt-tokens       # every prompt token
brash --dump-config              # the default brash.conf
```

If something in your configuration is wrong, brash starts anyway and tells you, with the
line number, under a logo that turns red and shakes:

![Config errors](docs/img/config-error.svg)

The icons in the pictures are plain characters of [Nerd Fonts](https://www.nerdfonts.com):
put them in any prompt and use a Nerd Font in your terminal.

## Documentation

**[GUIDE.md](GUIDE.md)** documents everything: the bar and its modes, all the prompt
tokens, the `command_history` / `command_result` lines, the logo and its animations, themes
(including writing your own), custom segments, key bindings, command-line options and
troubleshooting.

## License

[MIT](LICENSE).
