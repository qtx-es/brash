<h1 align="center"><a href="https://brash.qtx.es"><img src="www/logo.svg" alt="brash" width="352"></a></h1>

> **Note:** brash has been developed with the help of AI.

**A shell wrapper with an inline command bar**, in the style of the Claude Code CLI.
Type in a bar anchored to the bottom of the terminal; command output flows from the top of
the screen downwards and then into the real scrollback. It wraps the shell you already use,
so your aliases and tools keep working.

**Website: [brash.qtx.es](https://brash.qtx.es)**

![brash in use: the bar stays at the bottom while the output scrolls, a click copies the git branch, sudo is painted red, a typo is put right, a command of several lines, command blocks, the output as a table, Alt+O, the tour and several themes](docs/img/demo.gif)

* **A bar you can shape**: a line above and below the place you type, plus optional rows
  above and under it, showing the user, host, directory, git state, CPU and memory, the time,
  or the output of your own commands.
* **Four modes**: `full`, `simple`, `minimal` and `empty`, from everything to just the line
  you type on.
* **Several bars, one key**: `Shift+Tab` changes the bar while you work, through the modes or
  [bars of your own](#several-bars-one-key).
* **Themes**: 43 built in (Dracula, Nord, Solarized, Gruvbox, Tokyo Night, Catppuccin...) and
  your own `.theme` files. Prompts carry no color codes; every token has its color in the theme.
* **Prompts with bash syntax** (`\u`, `\h`, `\w`...) plus dozens more tokens: git branch and
  state, ahead/behind, staged/changed/untracked counts, last command time and status, uptime,
  battery, memory, CPU, public/private IP, Python environment, ssh...
* **Readline editing**, and a `Tab` that completes names, options and subcommands.
* **Nothing gets lost**: a history panel (`Ctrl+R`) with the result and directory of each command,
  command blocks (`Ctrl+↑`) to copy or fold what ran, a search of the output (`Alt+/`), `Alt+O` to
  take a word of it, and `Ctrl`+click to open a file or an address.
* **Colors as you type**, a palette of what it can do (`Alt+P`), recipes with holes, `z` to jump
  between directories, and the output of each command to compare, share or watch.
* **Commands of several lines**, your editor one key away, outputs as sortable tables, charts and
  JSON trees.
* **Go on from what was printed**: `| grep x` without running it again, `Alt+E` through the errors,
  a block pinned above the bar, and the session saved as a script, Markdown or a recording, with
  passwords and tokens hidden.
* **Less to remember**: `Alt+H` explains the options on the line, `Tab` offers branches, processes
  and containers with their details, `Alt+Q` queues the next command, `Ctrl`+click decodes
  timestamps and JWTs, and two outputs can be read side by side.
* **At hand**: `Alt+←`/`Alt+→` go back and forward through your directories, `Alt+V` puts an
  environment variable on the line, `Tab` after `ssh` offers your hosts, `brash-every` repeats a
  command saying what changed, a long command tells you when it ends, repeated commands are offered
  an alias, and a dangerous paste asks for a second `Enter`. The keys can be changed in `[keys]`.
* **`Tab` lists what a program knows**: branches, changed files, stashes, pods, units, compose services,
  `npm` scripts, `make` targets, tmux sessions, pull requests... and `Alt+J` shows the background jobs.
* **Questions on the bar**: when a command asks `[Y/n]`, a password or anything else, the question
  moves to the bar, highlighted, with what can be answered (`⏎ = Y`).
* **A persistent shell** by default (bash or zsh; `persistent_shell = 0` turns it off): variables, functions (oh-my-zsh), `source` and jobs
  (`Ctrl+Z`, `fg`, `bg`) stay.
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

and, inside it, `brash-tour` to see what it can do. The [guide](GUIDE.md#3-using-brash) shows each
thing in motion.

### Packages and crates.io

From the [latest release](https://github.com/s-brue/brash/releases/latest), for x86-64 and ARM64:

```sh
sudo apt install ./brash_*.deb              # Debian, Ubuntu...
sudo pacman -U brash-*.pkg.tar.zst          # Arch...
```

With Rust 1.88 or newer (the package is `brash-cli`, the command is `brash`):

```sh
cargo install brash-cli
```

Installed this way, brash does not update itself. To have it start with your terminal, as the
installer offers, run `brash --autostart` (and `brash --no-autostart` to undo it).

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

## Several bars, one key

Press `Shift+Tab` and the bar changes, keeping what you have typed. Out of the box it goes through
the four modes; with a few lines you make **bars of your own**, one for each thing you do:

![Shift+Tab goes through the four modes, and then through three bars of your own: work, system and focus](docs/img/bars.gif)

This is the whole `brash.conf` of the second half of the animation (with a
[Nerd Font](https://www.nerdfonts.com) in the terminal):

```ini
[style]
theme       = "tokyo-night"
mode        = "work"                    # the bar brash starts with
cycle       = "work, system, focus"     # what Shift+Tab goes through
bar_command = "❯ "                      # every bar has it, unless it says otherwise

[bar.work]                              # full mode, the default
bar_above_left  = " \N   \w"
bar_above_right = " \g \b \S \C \U"
bar_under_left  = " \L"
bar_under_right = " \R   \A"

[bar.system]
mode            = "simple"
bar_above_left  = " \h   \u"
bar_above_right = " \P   \F   \k"

[bar.focus]
mode              = "empty"
bar_command       = " \W ❯ "
bar_command_right = " \g"
```

Each `[bar.NAME]` has a `mode` and only the prompts that differ; `cycle` says which ones
`Shift+Tab` goes through. More in the [guide](GUIDE.md#bars-of-your-own-and-shifttab).

## Configure

Everything lives in one file, `~/.config/brash/brash.conf`, and every option in it is
commented out, with examples: uncomment what you want.

```ini
[style]
mode        = "full"            # full, simple, minimal, empty or one of your bars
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
brash --themes                   # choose one, seeing it on your bar
brash --list-prompt-tokens       # every prompt token
brash --dump-config              # the default brash.conf
```

If something in your configuration is wrong, brash starts anyway and tells you, with the
line number, under a logo that turns red and shakes:

![Config errors](docs/img/config-error.svg)

The icons in the pictures are plain characters of [Nerd Fonts](https://www.nerdfonts.com):
put them in any prompt and use a Nerd Font in your terminal. See [bars to copy](#bars-to-copy).

## Bars to copy

Copy a block into `~/.config/brash/brash.conf` (replacing the sections with the same name) and start brash again. You need a [Nerd Font](https://www.nerdfonts.com) in your terminal; without one, here and in your terminal, the icons show as empty boxes.

### Developer

Repository, git state, nearest tag and how long the last command took.

![Developer](docs/img/bar-developer.svg)

```ini
[style]
theme           = "tokyo-night"
bar_command     = "❯ "
bar_above_left  = " \N   \w"
bar_above_right = " \g \b \S \C \U"
bar_under_left  = " \L"
bar_under_right = " \R   \A"
```

### System monitor

CPU, memory, processors and uptime (CPU and memory need Linux).

![System monitor](docs/img/bar-system.svg)

```ini
[style]
theme           = "gruvbox-dark"
bar_command     = " "
bar_above_left  = " \h   \u"
bar_above_right = " \t"
bar_under_left  = " \w"
bar_under_right = " \P   \F   \Q   \k"
```

### Everything on the lines

The information sits inside the bar's two lines: no extra rows.

![Everything on the lines](docs/img/bar-lines.svg)

```ini
[style]
theme            = "catppuccin-mocha"
bar_command      = " "
bar_top_left     = "\_\_\u\_\_\_\h\_"
bar_top_right    = "\_\_\D{%d/%m}\_\_\_\A\_"
bar_bottom_left  = "\_\_\w\_"
bar_bottom_right = "\_\_\g\_"
bar_above_left   = ""
bar_above_right  = ""
bar_under_left   = ""
bar_under_right  = ""
```

### One line

`empty` mode, with icons in the history and result lines too.

![One line](docs/img/bar-one-line.svg)

```ini
[style]
theme             = "rose-pine"
mode              = "empty"
bar_command       = " \W  \g ❯ "
bar_command_right = " \A"
command_history   = " \c"
command_result    = "  \K   \R"
```

### Your own data

[Custom segments](GUIDE.md#10-custom-segments) show the output of any command.

![Your own data](docs/img/bar-segments.svg)

```ini
[segments]
files = "ls | wc -l"
todo  = "grep -c . notes.txt"

[style]
theme           = "synthwave-84"
bar_command     = "❯ "
bar_above_left  = " \w"
bar_above_right = " \x{files} files   \x{todo} to do"
bar_under_left  = " \!"
bar_under_right = " \P   \F"
```

## Documentation

**[GUIDE.md](GUIDE.md)** documents everything: the bar and its modes, all the prompt
tokens, the `command_history` / `command_result` lines, the logo and its animations, themes
(including writing your own), custom segments, key bindings, command-line options and
troubleshooting.

## License

[MIT](LICENSE).
