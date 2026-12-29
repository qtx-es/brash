# brash guide

Everything about brash and how to configure it. If you only want to try it, the
[README](README.md) is enough; come back here when you want to make it yours.

**Contents**

1. [What brash is](#1-what-brash-is)
2. [Install and uninstall](#2-install-and-uninstall)
3. [Using brash](#3-using-brash)
4. [Configuration file](#4-configuration-file)
5. [The bar: modes and rows](#5-the-bar-modes-and-rows)
6. [Prompts and tokens](#6-prompts-and-tokens)
7. [The lines around a command: `command_history` and `command_result`](#7-the-lines-around-a-command)
8. [The logo and the banner](#8-the-logo-and-the-banner)
9. [Themes and colors](#9-themes-and-colors)
10. [Custom segments](#10-custom-segments)
11. [Problems in the configuration](#11-problems-in-the-configuration)
12. [Command-line options](#12-command-line-options)
13. [Files, variables and platforms](#13-files-variables-and-platforms)
14. [Troubleshooting](#14-troubleshooting)
15. [Building, releases and contributing](#15-building-releases-and-contributing)

---

## 1. What brash is

brash is a shell wrapper with an inline command bar, in the style of the Claude Code CLI.
You type in a bar anchored to the bottom of the terminal; what commands print flows from the
top of the screen downwards and then scrolls into the terminal's **real scrollback**, so
your `tmux` copy mode and search keep working. By default the mouse wheel scrolls only the
output while the bar stays still (`fixed_bar`: see [The screen](#the-screen), where it is
also explained how to leave the wheel to the terminal).

![The bar, with Nerd Font icons in the prompts](docs/img/hero.svg)

* Every command is announced by a line (`◆ ~/project (main) ❯ ls`) and closed by another
  (`✓ 3ms`, or `✗ exit 1`). Both are fully configurable.
* The bar has a line above and below the place you type, and optional rows above and under
  it, where you can show the user, host, directory, git state, system load, the time, your
  own commands... through **prompt tokens**.
* Everything is colored by a **theme** (43 built in, plus your own `.theme` files). Prompts
  never carry colors: each token has its own color in the theme.
* It does not replace your shell. Commands run through the shell you choose (by default
  `$SHELL`: bash, zsh, fish...), so your aliases, tools and scripts keep working.
* One static binary, no dependencies, configured by one commented file.

brash runs on Linux (including WSL) and macOS, on x86-64 and ARM.

---

## 2. Install and uninstall

### Install the latest release

```sh
curl -fsSL https://brash.qtx.es/install.sh | sh
```

The script:

1. detects your system (Linux/WSL or macOS) and processor (x86-64 or ARM64);
2. downloads the matching **static binary** from the latest GitHub release and checks its
   SHA-256;
3. installs it in `~/.local/bin/brash` (no root, nothing system-wide);
4. if you have no `~/.config/brash/brash.conf` yet, creates one with **every option commented
   out** (an existing file is never touched);
5. looks for the common shells on your machine (bash, zsh, fish, tcsh/csh, nushell, xonsh,
   elvish, PowerShell) and **offers to start brash from each of them** (see
   [below](#start-brash-automatically-and-leave-with-it)): for every shell it asks, on the
   terminal, whether to add a few lines at the end of its startup file (see the table
   below). Nothing is changed without your yes. It works even when the script is piped into
   `sh`; with no terminal to ask on, it changes nothing;
6. tells you if `~/.local/bin` is missing from your `PATH`.

Options (add them after `sh -s --`):

```sh
# a specific version
curl -fsSL https://brash.qtx.es/install.sh | sh -s -- --version v0.2.0
# another directory for the binary
curl -fsSL https://brash.qtx.es/install.sh | sh -s -- --dir /opt/bin
# do not create brash.conf
curl -fsSL https://brash.qtx.es/install.sh | sh -s -- --no-config
# start brash from every shell found, without asking (handy for scripts and provisioning)
curl -fsSL https://brash.qtx.es/install.sh | sh -s -- --autostart
# never offer to touch the startup files
curl -fsSL https://brash.qtx.es/install.sh | sh -s -- --no-autostart
```

The installer **checks the download against its `.sha256`** (published with every release) and
installs nothing if that file cannot be downloaded, is not a sum, or does not match, or if the
system has no `sha256sum`/`shasum`. `--skip-checksum` installs without checking; it is only for
a mirror that has no checksum files. Redirects are followed only to `https`.

The same can be set with the variables `BRASH_VERSION`, `BRASH_INSTALL_DIR` and
`BRASH_BASE_URL` (a mirror of the release files). Running the installer again upgrades the
binary and keeps your configuration. To see the options your new version has that your
`brash.conf` does not mention yet, run `brash --dump-config`.

### Packages and crates.io

Every release also has a `.deb` and a pacman package, for x86-64 and ARM64, with the same
static binary (in `/usr/bin`):

```sh
sudo apt install ./brash_0.1.10_amd64.deb
sudo pacman -U brash-0.1.10-1-x86_64.pkg.tar.zst
```

There is no package repository: for a new version, download its package and install it the same
way. Remove it with `sudo apt remove brash` or `sudo pacman -R brash`.

With Rust 1.88 or newer, from crates.io (the package is `brash-cli`, the command is `brash`):

```sh
cargo install brash-cli        # run it again to update; cargo uninstall brash-cli removes it
```

These do not create `brash.conf` or touch your shells' startup files (`brash --autostart` does the
latter, [see below](#start-brash-automatically-and-leave-with-it)). For a configuration to
start from: `mkdir -p ~/.config/brash && brash --dump-config > ~/.config/brash/brash.conf`.

### Update

**Only a brash installed with `install.sh` updates itself.** One installed from a package or with
cargo, or built from source, never installs anything by itself, and its `brash-update` prints
what is new without installing it. The rest of this section is about the one that does.

**The notice.** A brash that is not going to install a new release by itself (those, or one with
`auto_upgrade = 0`) looks for it at startup and, if there is one, says it faintly at the right of
the command line for a few seconds: `brash 0.1.12 available: brash-update`. `update_notice = 0`
turns it off (nothing is looked for).

Inside brash, `brash-update` looks for a newer release, prints its changelog and asks before
installing it ([section 3](#3-using-brash)). Besides that, **at startup** brash looks by itself
(`[system] auto_upgrade`, on by default) and, if there is a newer release, installs it in the
background: how it goes is told at the right end of the command line (`bar_command_right`), and
the new version is used from the next start. `auto_upgrade = 0` stops the installing (the notice
above remains); the variable `BRASH_NO_UPGRADE` stops looking at all. `brash-update` does not
depend on them.
`brash-update` never writes in that place: it asks and answers in the terminal.

### Uninstall

```sh
curl -fsSL https://brash.qtx.es/uninstall.sh | sh
```

This removes the binary and the lines the installer added to your shells' startup files, and
keeps your settings and history, in case you come back. To
delete those too (`~/.config/brash` with `brash.conf` and your themes, and
`~/.brash_history`):

```sh
curl -fsSL https://brash.qtx.es/uninstall.sh | sh -s -- --purge
```

### Is brash a shell? Can it be my login shell?

brash is a **shell wrapper**, not a shell: it draws the bar, edits the line, and hands every
command to the shell you configured (`shell -c "..."`). It has no scripting language and no job
control of its own.

It can still stand where a shell is expected, because whenever it is not drawing the bar it
**gets out of the way and runs the shell it wraps** (`[system] shell`, else `$SHELL`, else
`/bin/sh`) with the very same arguments, so quoting, `$0`, options and the exit status are that
shell's own:

| You run | What happens |
|---|---|
| `brash` (on a terminal) | the bar |
| `brash -c 'cmd' [name [arg...]]` | the shell runs `cmd`; brash's exit status is the command's |
| `brash script.sh args` | the shell runs the script |
| `echo ls \| brash`, `brash -s`, or any use without a terminal | the shell reads its commands from standard input |
| `brash -lc 'cmd'`, `brash -e ...`, `brash --norc ...` | the shell gets the options as they are |

That is what `ssh host command`, `scp`, `rsync`, `git` over ssh, `sudo -u user -s` and programs
that run `$SHELL -c` need, so brash can be your **login shell** (`chsh -s "$(command -v brash)"`;
the path must be listed in `/etc/shells`). Say which shell does the work in `[system] shell`;
without it brash uses `$SHELL`, and when that is brash itself, `/bin/sh`. brash refuses to wrap
itself.

A login shell (`-l`, `--login`, or started with a name that begins with `-`, as `login` and
`sshd` do) normally reads `/etc/profile` and `~/.profile`. brash does not, so it asks the shell
it wraps for the environment of a *login* session (`shell -l -c env`, at most 10 seconds) and
takes it as its own before showing the bar: `PATH` and the rest of your profile are there.
Settings that only exist in an interactive session (aliases, functions) come from the shell's
rc file, as always.

Or use it **from** your shell: type `brash`, or make your shell start it (next section). brash
sets the variable **`BRASH=1`** in its own environment, so everything it starts (and any shell
you run inside it) can tell it is inside brash.

### Start brash automatically and leave with it

The lines the installer adds run `exec brash`, so brash takes the place of your shell. To make
sure that never costs you the session, **if brash cannot go on it starts your shell instead**: when
the terminal does not tell where the cursor is (some multiplexers and consoles), when it cannot be
used in raw mode, or after an internal error (a panic). It gives the terminal back as it was,
says why on the screen, and runs `$SHELL` (that shell does not start brash again: `BRASH=1` is
set). Only if that shell cannot run either does brash end, with exit status 70. Nothing needs to be
added to the startup file for this.

The installer offers to do this for you, for the shells it finds. A brash installed another way
(cargo, a package, from source) does the same with:

```sh
brash --autostart              # asks for each shell found
brash --autostart bash zsh     # adds it to those, without asking
brash --no-autostart           # takes the lines out of every startup file
```

Run `brash --no-autostart` before uninstalling. (If you forget, the lines do nothing once the
binary is gone.) The files:

| Shell | File it edits |
|---|---|
| bash | `~/.bashrc` (macOS: `~/.bash_profile`) |
| zsh | `~/.zshrc` (or `$ZDOTDIR/.zshrc`) |
| fish | `~/.config/fish/config.fish` |
| tcsh | `~/.tcshrc` |
| csh | `~/.cshrc` (only offered when there is no tcsh) |
| nushell | `~/.config/nushell/config.nu` (macOS: `~/Library/Application Support/nushell/config.nu`) |
| xonsh | `~/.xonshrc` |
| elvish | `~/.config/elvish/rc.elv` |
| PowerShell | `~/.config/powershell/Microsoft.PowerShell_profile.ps1` |

(`$XDG_CONFIG_HOME` is respected where the path starts with `~/.config`. The bash and zsh
blocks are tested; the others follow each shell's documentation but have not been run
against a real installation of it, so report any that do not work.) The lines it adds sit between
`# >>> brash >>>` and `# <<< brash <<<`, use the absolute path of the binary, and are removed
by `uninstall.sh`; running the installer again does not repeat them. To do it by hand for
these or any other shell, add a few lines at the **end** of the shell's startup file. They replace the shell with
brash (`exec`), so when you leave brash (`exit`, `Ctrl+D`) the shell is gone too, and a
terminal tab or an ssh session closes, as if you had exited the shell itself.

The conditions are important:

* **interactive and attached to a terminal**: otherwise `scp`, `ssh host command`, scripts
  and brash's own helper processes (which read your rc file to learn your aliases) would
  start brash too;
* **`BRASH` not set**: otherwise a shell you start *inside* brash (`bash`, `zsh`, `ssh`...)
  would start another brash;
* **`brash` exists**: if it is missing or you moved it, you still get your normal shell.

**bash** (`~/.bashrc`; if your login shells read `~/.bash_profile` and it does not load
`.bashrc`, add it there too)

```bash
if [[ $- == *i* ]] && [ -t 0 ] && [ -t 1 ] && [ -z "$BRASH" ] && command -v brash >/dev/null 2>&1; then
    exec brash
fi
```

**zsh** (`~/.zshrc`)

```zsh
if [[ -o interactive && -t 0 && -t 1 && -z "$BRASH" ]] && (( $+commands[brash] )); then
    exec brash
fi
```

**fish** (`~/.config/fish/config.fish`)

```fish
if status is-interactive; and isatty stdin; and isatty stdout; and test -z "$BRASH"; and command -q brash
    exec brash
end
```

**sh, dash, ksh** (`~/.profile` for login shells, or the file named by `$ENV` for every
interactive shell, usually `~/.shrc`)

```sh
case $- in
    *i*) if [ -t 0 ] && [ -t 1 ] && [ -z "$BRASH" ] && command -v brash >/dev/null 2>&1; then exec brash; fi ;;
esac
```

**tcsh / csh** (`~/.tcshrc` or `~/.cshrc`)

```tcsh
if ($?prompt && ! $?BRASH) then
    if ( { which brash >& /dev/null } ) exec brash
endif
```

**nushell** (`~/.config/nushell/config.nu`)

```nu
if ($env.BRASH? | is-empty) and (which brash | is-not-empty) {
    exec brash
}
```

If you do not want to touch your rc files, you can start brash from the terminal itself:
set the "command" of your terminal's profile to `brash`, or in tmux
`set -g default-command brash`. When brash exits, the window closes.

**xonsh** (`~/.xonshrc`)

```python
import os as _os, sys as _sys
if _sys.stdin.isatty() and _sys.stdout.isatty() and not _os.environ.get("BRASH") and _os.access("/home/you/.local/bin/brash", _os.X_OK):
    _os.execv("/home/you/.local/bin/brash", ["/home/you/.local/bin/brash"])
```

**elvish** (`~/.config/elvish/rc.elv`)

```elvish
if (and (not (has-env BRASH)) ?(test -t 0) ?(test -t 1) ?(test -x ~/.local/bin/brash)) {
    exec ~/.local/bin/brash
}
```

**PowerShell** (`$PROFILE`, usually `~/.config/powershell/Microsoft.PowerShell_profile.ps1`;
PowerShell has no `exec`, so it starts brash and then exits)

```powershell
if (-not $env:BRASH -and -not [Console]::IsInputRedirected -and -not [Console]::IsOutputRedirected -and (Test-Path "$HOME/.local/bin/brash")) {
    & "$HOME/.local/bin/brash"
    exit
}
```

**A way out.** If you ever break `brash` (a bad config cannot, brash always starts, but a
bad binary can), start your shell without the rc file (`bash --norc`, `zsh -f`) or with the
variable set (`BRASH=1 bash`), and fix or remove the lines.

### From source

See [section 15](#15-building-releases-and-contributing).

---

## 3. Using brash

### How a command runs

New here, or looking for something? Type `brash-tour`: everything brash does, in groups (writing, directories and files, output,
running, git, AI agents, tmux, look), with a little demonstration of the one you are on, and an index of every command and every key.
`/` finds any word in all of it, options of `brash.conf` too: `brash-tour ports`, or `brash-tour idle_fx`, opens at the page that has it.
`Enter` opens a topic, with a demonstration on each page. In it `←` `→` move, `Enter` takes the example of the page to your line
(nothing runs until you press `Enter` again), `m` goes back to the menu and `q` leaves; `i` in the menu is the introduction.

![brash-tour: a page for each thing brash does, with a little demonstration](docs/img/tour.gif)

You type a command and press Enter. brash:

1. prints the command line (`command_history`), runs the command through your shell
   (`shell -c "..."`, inside a pseudo-terminal, so colors and progress bars work), streams the
   output above the bar, and prints the result line (`command_result`);
2. while it runs, the bar shows your prompt, a spinner and the command; **keys go to the
   program**, so you can answer prompts and press `Ctrl+C`.

![A running command](docs/img/running.svg)

**Aliases** are read once at startup from your shell (`shell -i -c alias`), so the ones in
your `.bashrc` / `.zshrc` work. An alias that stands for one of the built-in commands below
(`alias cdb='cd ~/repos'`) is expanded by brash, so it does change brash's directory (a shell
that only ran it would change its own and brash would stay where it was); this also works for
an alias of an alias, and with `&&` after it (`cdb && ls`). Fish aliases are left to fish. Functions and shell variables do **not** survive between
commands: each command is a fresh `shell -c`, unless you turn on the
[persistent shell](#the-persistent-shell-and-its-jobs).

**Built-in commands** (handled by brash itself, because they must change brash's own state):

| Command | What it does |
|---|---|
| `cd [dir]`, `cd -` | change directory (`~`, `~/x`, relative and absolute paths, quotes and `\ ` escapes, `$VAR`, `-L`/`-P`) |
| `cd dir && command`, `cd dir; command` | change directory, then the shell runs `command` there (with `&&` only if the `cd` worked). A `cd` further along the line (`make && cd build`) runs in the shell and does not move brash |
| `pushd [dir]`, `popd` | a stack of directories, only inside brash: `pushd dir` saves where you are and goes to `dir`, `pushd` alone swaps with the last saved one, `popd` goes back to the last saved one and forgets it. Both print the stack (where you are first, then what is saved, the last pushed first) and only change it if the `cd` worked. `pushd dir && command` works like `cd dir && command`. The stack is not shared with the shells that run your commands |
| `+ [dir]`, `-` | short names for `pushd [dir]` and `popd`. `-` is a command only on its own (`- x` goes to the shell), and `cd -` is still the previous directory |
| `export NAME=value`, `unset NAME`, `NAME=value` | change the environment of brash and everything it starts afterwards |
| `clear` | clear the screen **and** the scrollback, and put the bar back at the bottom |
| `exit [code]`, `quit` | leave brash (also `Ctrl+D` on an empty line) |
| `brash-version` | print the version of brash |
| `brash-update` | look for a new release, print what is new in it (the `CHANGELOG.md` entries after your version) and ask `Update to brash X? [Y/n]`; on yes it installs it, and you restart brash to use it. It talks on the terminal like any interactive program (`brash --update` does the same from any shell). `brash-upgrade` is its old name |
| `z words` | go to the [directory you use](#going-to-a-directory-you-use) |
| `brash-config [setting]` | choose settings, with examples, and write them in `brash.conf`; also `export NAME`, `import NAME` and `doctor [fix]` |
| `brash-tour [topic]` | a menu of tours, one for each thing brash does |
| `brash-table [file]` | the last output, or a file, [as a table](#tables) |
| `brash-diff`, `brash-share`, `brash-watch` | [compare, share or watch](#compare-share-and-watch) what ran |
| `brash-every [TIME] COMMAND` | [run it again and again](#running-a-command-again-and-again), saying what changed |
| `brash-stats`, `brash-grep`, `brash-trust`, `brash-doctor` | what the history says of you; lines of the output that match; a project's `.brash`; what the terminal does |
| `brash-win`, `brash-send`, `brash-panes`, `brash-beside`, `brash-grab` | [windows and panes of tmux](#tmux) |
| `brash-git [log\|commit\|branch...]` | [the repository on a screen](#git-on-a-screen-of-its-own): stage, commit, branches, rebases... (`Alt+G`) |
| `? words` | [the command that does it](#your-ai-agents), written by your AI, on the line |
| `brash-why [question]` | why the last command failed, and what to run (`Alt+A`) |
| `brash-agents` | the AI agents that are open, and which wait for you (`Alt+M`) |
| `brash-tell [agent] [diff \| file] [words]` | give the last output, your changes or a file to an agent in another tmux pane |
| `brash-touched` | what the last agent changed, to read it or undo it |
| `brash-try [agent,agent] task` | the same task to several agents, each in its copy; alone, compares them |
| `brash-chats` | your conversations with them, to go on with one |
| `brash-repos` | [all your repositories](#all-your-repositories), and what is left to do in each |
| `brash-peek [file]` | [what is in a file](#what-is-in-a-file), a folder or a `.zip` (`Alt+I`) |
| `brash-clips`, `brash-ports [words]` | [what you copied before](#what-you-copied-before) (`Alt+K`); [which program has each port](#which-program-has-a-port) (`Alt+N`) |
| `brash-rehearse COMMAND` | [try it apart](#rehearsing-a-command) and see what it would change (`Alt+Z`) |
| `brash-note [-d \| TEXT]` | [a note](#notes-on-a-command) about the last command; alone, all of them |
| `brash-origin [--again] [FILE]` | [which command made a file](#where-a-file-comes-from), and from which others |
| `brash-script [FILE]` | [the session as a clean script](#the-session-as-a-script) |
| `brash-river`, `brash-sky` | [the day as a river, the commits as a sky](#the-river-and-the-sky) |
| `brash-alias`, `brash-notify` | [short names](#short-names-for-long-commands) and [being told](#telling-you-when-a-command-ends) |
| `recipe` | your [commands with holes](#recipes) |
| `brash-themes` | the [gallery of themes](#choosing-one-and-base16-schemes) |

All of them are completed with `Tab` and suggested while you type, like the commands of your `PATH`.

Lines that use shell syntax brash does not parse (pipes, `;`, `&&`, redirections, `$(...)`)
are simply handed to the shell. That includes `cd $(command)` and `cd dir | other`: they run, but
brash does not change directory.

### The persistent shell and its jobs

With bash or zsh as your shell (and `persistent_shell = 1` in `[system]`, which is the default), one
shell stays for the whole session and runs every command; with another shell, or with
`persistent_shell = 0`, each command runs apart (your aliases are read, but not your functions):

* variables, functions, `source venv/bin/activate`, `shopt`/`setopt` and the like stay from one
  command to the next, and your `.bashrc` or `.zshrc` is read as any interactive shell reads it
  (with its `PROMPT_COMMAND` or `precmd` hooks, so zoxide or direnv work);
* `Ctrl+Z` stops what runs, `fg` brings it back, `bg` lets it go on behind, `command &` starts it
  there and `jobs` lists them. `\j` in a prompt says how many there are. Leaving with jobs has to
  be asked twice;
* `cd`, `pushd`, `export`... are the shell's own, and brash follows its directory and environment.

If the shell ends (`kill $$`, `set -e` and a failure), the next command starts another, without
what the first one had. The command and the environment go between the two in a directory only you
can read, in `$XDG_RUNTIME_DIR` (or `/tmp`), removed on leaving. Off by default: without it each
command starts clean. In zsh the jobs are numbered from `[2]` (the first number is taken by the
way brash hands zsh its commands), so use the number `jobs` shows, or `%%`.

![Variables and functions stay, Ctrl+Z stops a program, bg and jobs work](docs/img/jobs.gif)

### Going to a directory you use

`z bra` goes to the directory where you have run the most commands (the recent ones counting more)
among those whose path has `bra` in its last name; `z rep bra` also asks for `rep` before it.
Lower case matches capitals too. `z` alone, `z -` and `z dir` work like `cd`. If you already have
a `z` (zoxide's, an alias, a program), it is yours that runs; zoxide's is a shell function, which
only the persistent shell has.

### Did you mean...?

After a command that fails, the empty line may offer, faintly, what you meant: `git status` after
`gti status`, the subcommand `git` or `cargo` suggest, or the same with `sudo` when it was not
allowed. `→`, `End` or (on an empty line) `Tab` takes it; nothing runs by itself. `suggest = 0` in `[style]` turns it off.

### Interactive and full-screen programs

Programs that need the whole terminal (`vim`, `less`, `htop`, `ssh`, `top`, `man`, REPLs,
`docker run -it`, `git log`, AI agents...) are recognized by name and run directly on the
terminal; when they finish, the bar comes back where it was. This includes `sudo`/`doas`
followed by one of those (`sudo vim x`, `sudo -i`), and git commands that open an editor or
a pager (`git commit` without `-m`, `git add -p`, `git log`...).

Anything not on the list that switches to the alternate screen (`ESC [ ? 1049 h`) is detected
automatically and handed the terminal as well.

### Line editing

The bar is edited like bash's readline:

| Keys | Action |
|---|---|
| `Ctrl+A` / `Ctrl+E`, `Home` / `End` | start / end of the line |
| `Ctrl+B` / `Ctrl+F`, `←` / `→` | one character back / forward |
| `Alt+B` / `Alt+F`, `Ctrl+←` / `Ctrl+→` | one word back / forward |
| `Ctrl+K`, `Ctrl+U`, `Ctrl+W`, `Alt+D`, `Alt+Backspace` | kill to the end, to the start, the previous word, the next word, the previous word |
| `Ctrl+Y`, `Alt+Y` | yank the last kill, then rotate through the kill ring |
| `Alt+.` | insert the last argument of the previous command |
| `Ctrl+T`, `Alt+T` | transpose characters / words |
| `Alt+U`, `Alt+L`, `Alt+C` | upper-case, lower-case, capitalize the word |
| `Ctrl+_` | undo |
| paste | the text goes on the line, keeping its [lines](#commands-of-several-lines) (control characters are dropped), and **is never run by itself**: read it, then press `Enter`. It needs a terminal that supports bracketed paste (all the usual ones do); while a program runs, the text goes to it as typed |
| `Enter`, `Alt+Enter` | run; a [new line](#commands-of-several-lines) if the command is unfinished, or anywhere with `Alt` |
| `Ctrl+X Ctrl+E` | edit the line in [your editor](#the-editor) |
| `Alt+O` | [take a word of the output](#taking-things-from-the-output) |
| `Alt+←` / `Alt+→` on an empty line | [back / forward](#back-to-the-directory-before) in the directories you went through |
| `Alt+V` | an [environment variable](#an-environment-variable-on-the-line) on the line |
| `Alt+J` | the [jobs in the background](#jobs-in-the-background) |
| `Alt+P`, `F1` | the [palette](#the-palette) |
| `Ctrl+D` | delete the character under the cursor; exit on an empty line |
| `Ctrl+L` | clear the screen |
| `Ctrl+↑` | choose among the [command blocks](#command-blocks) |
| `Ctrl+C` | clear the line (while a command runs, the key goes to the program and interrupts it) |
| `↑` / `↓`, `Ctrl+P` / `Ctrl+N` | previous / next command in the history |
| `Alt+↑` / `Alt+↓` | the same, but only through the commands that begin with what is written (`grep` and `Alt+↑`: your last greps). With `history_up = "up"` and `history_down = "down"` in [`[keys]`](#keys-of-brash) the arrow alone does it |
| `Alt+<` / `Alt+>` | first / last entry of the history |
| `Ctrl+R` | the [history panel](#the-history-panel) (with `history_panel = 0`, incremental search backwards) |
| `Alt+/` | [search the output](#searching-the-output) |
| `Ctrl+S` | incremental history search forwards (`Enter` accepts, `Esc`, `Ctrl+G` or `Ctrl+A` cancels) |
| `Tab` | [complete](#completing-with-tab): proposes a match on the line, with a list of them above it |
| `Shift+Tab` | with those matches shown, back through them; otherwise the next [bar](#bars-of-your-own-and-shifttab) (`shift_tab_mode`) |

#### Completing with `Tab`

`Tab` puts the first match on the line. What all the matches share is filled in; the rest, the part
**underlined**, is a proposal, and with several matches the list floats above the line.

The first is the one you are most likely to want: what you have used in this directory comes first,
then what you have used anywhere (the more often and the more lately, the higher), then the rest in
alphabetical order. So `c` and `Tab` offers `cargo` before a `cal` you never run.

| With a proposal on the line | What happens |
|---|---|
| `Tab`, `Shift+Tab`, `↑`, `↓` | another one |
| `Backspace` | the whole proposal goes, and the list stays; a second one also takes away what was filled in (`inf`, `informe-2026-0`, back to `inf`) |
| a letter or a number | goes in place of the proposal, to narrow the list (nothing is proposed until the next `Tab`) |
| a space or a sign (`.` `-` `_` `/` `:` `=` ...) | **takes** the proposal and goes after it: `config.yaml` then `.bak` |
| `→` | takes it |
| `Enter` | **takes** the one chosen, with the list open; it does not run the line (a second `Enter` does). With a single match, already on the line, it runs it as you see it |
| `Esc` | back to what you wrote, and the list closes |

A single directory is completed with a `/` at the end, to go on into it (`cd repos/` then `Tab`
again). When there is nothing to go on to it is left without it: for `cd`, a directory with no
directories inside (`cd solo`); for the rest, an empty one.

While the list is open it follows what you write and rub out: it hides when nothing completes the
word, comes back when something does, and is over when you go on to another word. To narrow with
a sign, press `Backspace` first; to stick letters on a proposal (`file1` to `file12`), `→` first.

**Options, subcommands and the like** (`git che` → `checkout`, `ls --col` → `--color`, branches,
packages) are asked to **fish** if it is installed, which also says what each one is, in the list;
otherwise to **bash-completion** (the `bash-completion` package). Only asked: your commands still
run in your shell. They are asked apart: if they take long, the files are listed meanwhile and you can
go on writing. Where they know nothing, brash completes file names. `completion_from` in
`[style]` chooses: `auto` (the default), `fish`, `bash` or `none`. The faint preview after the
cursor does not ask them.

With `completion_anywhere = 1` in `[style]`, when no name begins with the word, `Tab` offers those
that have it inside: `compose` finds `docker-compose.yml` (small letters match capitals too).

Which characters take a proposal is `completion_accept` in `[style]`:

```ini
[style]
completion_accept = " ./"     # only these
completion_accept = none      # none: only → (and every character goes after what you wrote)
```

**Completion preview.** By default (`command_preview = 0` in `[style]` turns it off), brash shows, in a faint color after
the cursor, what you are most likely to want next:

1. what `Tab` would complete right now: the rest of the only match, or the start the several
   matches have in common (`cat Car` shows `go.` for `Cargo.lock` and `Cargo.toml`);
2. when the matches have nothing more in common (`ca` could be `cal`, `cargo`, `cat`...), the
   **last command of your history** that began like the line (`ca` shows `t notes.txt` if you
   ran `cat notes.txt` before);
3. and, with no such command, the first match.

Press `→`, `End`, `Ctrl+E` or `Ctrl+F` at the end of the line to take it as typed (on an empty line, `Tab` takes the suggestion too; with something written, `Tab`
completes as usual); keep typing and it adjusts. It is worked out in the background, so typing
never waits, even with fish. Its color is the theme key `preview` (in every theme it is a gray
between the theme's muted color and its text color, with no hue of its own so it is not taken for
the command; the `terminal` theme uses the terminal's dark gray, dimmed).

![Completion preview](docs/img/preview.svg)

**Completion.** By default brash completes command names (from your `PATH`) and file names.
When the configured shell is **fish** (`[system] shell = "fish"` or `$SHELL`), brash asks fish
itself (`complete -C`), so you get fish's completions: subcommands (`git ch` → `checkout`,
`cherry-pick`), options, branches, hosts, packages, and whatever you have in
`~/.config/fish/completions` or in `config.fish`. If fish does not answer within 5 seconds, or has
nothing to offer, brash falls back to its own completion. For other shells (bash, zsh...) brash
uses its own: their programmable completion cannot be asked for in the same way.

The history is kept in `~/.brash_history` (the last 2000 commands are loaded; the file is shortened to
them when it passes 4000; `[system] history_file` and `history_size` change both). Only its owner can read it (mode `0600`). A command typed **with a space
before it is not recorded**, which is how to keep a password out of it, and the same command twice in a
row is kept once.

If the typed command is longer than the terminal is wide, the bar **grows upwards**; it
shrinks again when you delete text.

![Completion](docs/img/completion.svg)

### Colors as you type

The command is in the color of success, or of error if there is no such command (while you are
still writing a name that can become one, it has no color); options, strings and variables have
their own, files that exist are underlined. `highlight = 0` in `[style]` turns it off. A line with
`sudo` keeps its warning colors.

![Colors as you type, what you meant after a failure, Tab and the palette](docs/img/typing.gif)

### The palette

`Alt+P` or `F1` opens a list of what brash can do, with the key or command of each, and your
recipes. Type to find, `Enter` to do it, `Esc` to leave.

### Commands of several lines

`Enter` on an unfinished command (an open quote or block, `|`, `&&` or `\` at the end, a here
document) goes to the next line instead of running it; `Alt+Enter` does it anywhere. `↑`/`↓` move
between the lines, `Home`, `End`, `Ctrl+K` and `Ctrl+U` work on the line of the cursor, and a paste
keeps its lines. `Enter` on an empty last line runs it as it is. The history keeps them whole.
(Some terminals keep `Alt+Enter` to themselves.)

![A command of several lines, kept whole in the history and edited in nano](docs/img/multiline.gif)

### The editor

`Ctrl+X Ctrl+E` opens the line in your editor; what you save takes its place, and runs when you
press `Enter`. `e` on a [block](#command-blocks) opens what the command printed. The editor is
`editor` in `[system]`, else `$VISUAL`, `$EDITOR` or `vi`; your shell runs it, so an alias works.

### Taking things from the output

`Alt+O` lists the words of what the commands printed (paths, names, hashes, numbers), the newest
first. Type to narrow, `Enter` puts one where the cursor is.

![Alt+O takes a word of the output; the output as a table, sorted and filtered](docs/img/output.gif)

### Recipes

A recipe is a command you keep, with holes to fill:

```console
recipe add dsh docker exec -it {{container}} bash
recipe dsh          # on the line: docker exec -it ‹container› bash
```

What you type takes the place of the hole the cursor is on, and `Tab` goes to the next; `Enter`
runs it once they are all filled. `recipe` lists them and `recipe rm dsh` forgets one. They are in
`~/.config/brash/recipes`, one `name = command` per line. Only `{{plain names}}` are holes, so the
`{{.Name}}` of docker stays as it is.

When you run a long command several times changing one word of it (`docker exec -it web bash`, then
`db`, then `api`), brash offers to keep it: the line shows `recipe add ...` faintly and `→` takes
it, to change the name if you like. `suggest = 0` in `[style]` turns it off, with the other
suggestions.

### The history panel

`Ctrl+R` opens a panel over the output with the commands of your history, each once, the last used
next to the line. Beside each: whether it worked (`✓` / `✗`), where it was run, on which branch,
how long it took and how long ago (fewer columns on a narrow terminal).

Type to search; what is on the line when you open it is the first search. Words separated by spaces
must all be there, in any order. A word matches as it is or as letters in order (`gst` finds
`git status`), the whole ones first; lower case matches both cases, a capital only itself.

| Keys | Action |
|---|---|
| `↑` / `↓`, `Ctrl+R` / `Ctrl+S`, wheel | move in the list |
| `Tab` | look everywhere, only in this repository, only in this directory |
| `Enter` | put the command on the line (it is not run); the arrows `←` `→` do too, and move in it |
| click on a command | copies it (it says `Copied ...` on the bar) and leaves the panel open on it |
| `Esc`, `Ctrl+G`, `Ctrl+A` | close, leaving the line as it was |

What the panel knows about each run is kept in a file beside the history
(`~/.brash_history.meta`), private and as long as the history. Commands run before this
version, or from elsewhere, show without those columns and only under *everywhere*; one typed with
a space before it is kept in neither file.

### What the options do

`Alt+H` shows, over the bar, what each option written on the line does (`tar -xzf`: the three, one
by one). It follows as you write, and with an option half written lists those that begin like it.
`Esc` closes it. It reads the manual (`man`); where there is none, it runs the program with
`--help`, and only programs installed in the system (`/usr`, `/bin`, `/opt`, Homebrew, cargo): a
script of your own is never run for this.

### Choosing from a list with `Tab`

Where a name goes that a program can list, `Tab` opens a list with what is known of each. Type
any of it to find one, `Enter` puts it on the line, `Esc` leaves the line as it was. When nothing
there has what you had written, `Tab` completes as always.

| After | The list |
|---|---|
| `git switch` | the branches, local first; those only in a remote under the name `switch` finds them by (`origin/x` as `x`) |
| `git checkout`, `merge`, `rebase` (also `--onto`), `log`, `diff`, `reset --hard`, `restore --source`, `branch --contains` | branches and tags: when, and the last commit; what follows a remote one is not repeated |
| `git switch -c NAME`, `checkout -b NAME`, `branch NAME`, `worktree add -b` | where to start it from, once the name is written |
| `git branch -d` (`-dr` for remote ones), `-m`, `-c`, `--unset-upstream` | the local branches; for `-m` and `--unset-upstream` the one you are on comes first |
| `git branch -u`, `--set-upstream-to` | the remote branches to follow, then the local one that follows |
| `git push` (`-u`) `REMOTE` | your branches, the one you are on first |
| `git pull REMOTE`, `git fetch REMOTE`, `git push --delete REMOTE` | the branches of that remote |
| `git commit --fixup`, `--squash` | the last commits |
| `git add`, `restore`, `checkout --` | the files that changed, and how (modified, staged, untracked...) |
| `git stash apply`, `pop`, `drop`, `show` | the stashes, with their message |
| `git cherry-pick`, `show`, `revert` | the last commits, with author and date |
| `git tag -d` | the tags |
| `git push`, `pull`, `fetch`, `remote remove`... | the remotes, with their address |
| `git worktree remove`, `git submodule update` | the worktrees and the submodules |
| `kill` | the processes: CPU, time and command |
| `docker` or `podman` `exec`, `logs`, `stop`, `rm`, `top`, `stats`, `pause`, `port`, `diff`... | the containers: image and state |
| `docker rmi`, `run`, `image rm`; `volume rm`; `network rm` | images, volumes, networks |
| `docker compose up`, `logs`, `restart`... (`docker-compose`) | the services of the compose file |
| `kubectl logs`, `exec`, `describe pod`... | the pods, with their state (follows `-n` and `--context`) |
| `kubectl get`, `describe`, `delete`, `edit`, `scale` + `deploy`, `svc`, `sts`, `ds`, `cm`, `secret`, `job`, `cronjob`, `ing`, `node`, `pvc`, `rs`; `kubectl rollout restart`, `status`, `undo`... + the kind | the names of that kind (follows `-n` and `--context`) |
| `kubectl -n`, `kubens` | the namespaces |
| `kubectl config use-context`, `--context`, `kubectx` | the contexts, the current one marked |
| `systemctl restart`, `status`...; `journalctl -u` | the units, failed first (`--user` is followed) |
| `mount`, `umount` | the disks that are not mounted, the ones that are |
| `export`, `unset` | the environment variables |
| `npm run`, `pnpm run`, `yarn run`, `bun run` | the scripts of `package.json`, with their command |
| `make`, `just`, `task` | the targets, with their comment |
| `cargo run --example`, `--bin`, `--test`, `--bench` | those of the project |
| `pip install -r`, `python -m`, `source` | requirement files, modules, virtual environments |
| `tmux attach -t` (and `kill-session -t`...) | the sessions, with their windows |
| `gh pr checkout`, `view`...; `gh issue close`...; `gh run view`... | pull requests, issues, runs |

A program that is not installed, or does not answer in two seconds, offers nothing and `Tab` goes on
as always; what comes from a cluster or a service is kept for five seconds, so a second `Tab` is
immediate. `choosers = 0` in `[style]` turns all of it off, and `choosers_skip = kubectl, gh` only
for those programs.

### Jobs in the background

With the persistent shell, `Alt+J` (`jobs` in `[keys]`) opens a list of the jobs the shell has
(`sleep 60 &`, `Ctrl+Z` on a program), each with what can be done to it: **bring it to the front**
(`fg %1`), **go on behind** (`bg %1`, for the stopped ones) or **end it** (`kill %1`). Type to find
one and `Enter` does it. The list is what the shell said when it last waited for a command.

### Queuing the next command

While a command runs, `Alt+Q` lets you write the next one on the bar (`then ❯`), and `Enter` leaves
it waiting; more can be added the same way. Each runs when the one before ends well. If it fails,
what was waiting is put on your line instead. Full-screen programs (`vim`, `less`) keep all the
keys.

### Command blocks

Each command and what it printed is a block. `Ctrl+↑` chooses the last one, marked with a bar at
its left (green if the command worked, red if it failed), and then:

![Choosing a block, folding and copying it, searching the output and the history panel](docs/img/blocks.gif)

| Keys | Action |
|---|---|
| `↑` / `↓` | the block before / after, scrolling to it |
| `c` | copy what the command printed (all of it, also what is off screen or folded) |
| `y` | copy the command |
| `e` | open the output in [your editor](#the-editor) |
| `t` | see the output [as a table](#tables) |
| `m` | copy the command and its output as Markdown |
| `s` | save the block as a picture, [SVG](#compare-share-and-watch) |
| `d` | [compare](#compare-share-and-watch) with the run before of the same command |
| `w` | run it again when files change |
| `j` | see the output [as a JSON tree](#json) |
| `\|` | [give the output to another command](#going-on-from-an-output) |
| `?`, `a` | [ask your AI](#your-ai-agents) to explain it; give it to an agent that is open |
| `p` | [pin it](#pinning-a-block) above the bar, or let it go |
| `n` | [write a note](#notes-on-a-command) about it |
| `x` | mark it, to [save it](#saving-the-session) with others |
| `v`, then `v` on another | see the two [side by side](#side-by-side) |
| `/` | [search the output](#searching-the-output) |
| `Enter` | put the command on the line, to edit it or run it again |
| `Space`, `Tab` | fold the block into one line (`❯ cargo build   ▸ 214 lines folded   ✓  12s`, with the label in the theme's warning color), or unfold it |
| `Esc`, `q` | back to the line; typing anything else does the same |

Nothing is folded unless you fold it. Blocks need `fixed_bar` (on by default), and go away with
`clear`. Full-screen programs leave no output to copy. Folding changes what brash paints, not
what is already in your terminal's own scrollback. Copying travels as OSC 52, so it works over
`ssh`; see **Selecting and copying** below for the terminals that take it.

While you are among the blocks, a box over the bar lists these keys.

### Tables

`t` on a block, or `brash-table` for the last command (`brash-table file.csv` for a file), shows it
as a table on a screen of its own: CSV, TSV, `a | b`, or the columns of `ps`, `docker ps`, `df`,
`ls -l`, `kubectl`... Arrows (or `h j k l`) move, `s` sorts by the column (again: the other way;
sizes and percentages sort as numbers), `/` keeps the rows that have what you type, `g` draws the
column you are on as bars (if it has numbers), `Enter` puts the cell on your line, `q` leaves. Columns separated only by blanks are a guess: check them when
a value has spaces.

### JSON

`j` on a block, or `brash-json` for the last command (`brash-json file.json` for a file), shows the
JSON as a tree on a screen of its own. Lines before it (the progress of `curl`) are skipped, and
several values one per line are read as a list.

| Keys | Action |
|---|---|
| `↑` `↓`, `PageUp` `PageDown` | move |
| `→` `←`, `Space` | open and close |
| `*` / `-` | open everything / close everything |
| `/`, then `n` | search names and values, then the next one |
| `Enter` | put the path of the field on your line, as `jq` writes it (`.items[0].name`) |
| `p` / `y` | copy the path / the value |
| `q`, `Esc` | leave |

### Going on from an output

A line that starts with `|` works on what the last command printed, **without running it again**:

```
❯ cargo build 2>&1
❯ | grep -A3 warning
❯ | grep -c error
```

Each of these reads the output of `cargo build`: lines that start with `|` are not read by the
next one, so you can try one filter after another. `|` on a block uses that block instead. The
command gets the text without colors.

### Jumping between errors

`Alt+E` opens in [your editor](#the-editor) the first `file:line` of what was last printed, and each
`Alt+E` after it the next one (`Alt+Shift+E`: the one before). It knows `src/ui.rs:42:7`, the
`File "x.py", line 3` of Python and `x.ts(3,4)`. Only files that exist count, seen from the
directory you are in.

### Copying without block mode

`brash-copy` sends what the last command printed to the clipboard (through the terminal, like `c` on
a block). `brash-copy -c` copies the command itself, and a number goes further back: `brash-copy 2` is
the output of the command before the last one, `brash-copy -c 3` the command of the third.

### What you copied before

`brash-clips` (`Alt+K`) lists the last things copied from brash (blocks, words, a click, the mouse, a hash in `brash-git`), the last
one first: write to find one, `Enter` puts it on your line, `Ctrl+Y` copies it again. They are kept in memory only, and go away when
brash ends. `clip_history` says how many (50); `0` keeps none.

### Which program has a port

`brash-ports` (`Alt+N`) lists the ports something listens on: the program, its directory and its number, yours first. Write to find
one (`brash-ports 8080` begins there); `Enter` on it offers what can be done: open it in the browser, go to its directory, end the
program, end it by force. Of the programs of other users only the port is known.

### Pinning a block

`p` on a block, or `brash-pin`, keeps what it printed just above the bar (a third of the screen at
most) while you go on working. If you run the same command again, what is pinned is what it prints
now. To let it go, `brash-unpin` (also in the palette), or `p` on the same block; `p` on another
block pins that one instead.

### Notes on a command

`n` on a block, or `brash-note TEXT` for the last command, writes a note about it: *this is the one that fixed nginx*. It is seen
under what the command printed, and next to the command in the [history panel](#the-history-panel), where `Ctrl+R` finds it by the
words of the note too, in any other session. `n` again changes it; `brash-note -d`, or leaving it empty, takes it away; `brash-note`
alone lists them all. The quotes around it are not needed, and `'` or `!!` in it mean nothing.

They are kept beside the history (`~/.brash_history.notes`), private like it and as long. The note of a command that is not in the
history (typed after a space) is only on the screen.

### Side by side

`v` on a block, move to another and `v` again, or `brash-side` for the last two commands: the two
outputs in two columns on a screen of their own, with what they share at the same height and what
differs in color. `↑` `↓` `←` `→` move, `n` and `p` go to the next and the previous difference, `q`
leaves.

### Decoding

`Ctrl`+click on a timestamp (seconds or milliseconds since 1970), a base64 text, a JWT or something
with `%20` escapes writes what it says under the output. `brash-decode TEXT` does the same without
the mouse. The signature of a JWT is not checked.

### Questions that a command asks

When a running command stops and waits for you (`Continue? [Y/n]`, `Overwrite? (y/N)`, a password,
`Press Enter to continue`, a menu, `git add -p`), the question **moves to the bar**, where you
answer: it is in bold, its list of answers in the accent color (the one `Enter` gives underlined),
what you type goes right after it, and the lines of the bar turn to the warning color. At the right of
the bar it says what can be answered:

| The command asks | The bar says |
|---|---|
| `[Y/n]`, `(yes/no)` | `Y yes · n no · ⏎ = Y` |
| `[y,n,q,a,d,/,e,?]` | each letter, with `q quit` and `? help` |
| `Port [8080]:` | `⏎ = 8080` |
| `Choose [1-3]:` | `1–3` |
| `Press Enter`, `Press any key` | `⏎ continue`, `any key` |
| a password (what is typed is not shown) | `🔒 hidden · ⏎ send`, and dots for what you type |
| anything else that ends in `?` or `:` | `⏎ send` |

When the program wants a line (most do), the keys carry a `⏎`: `y⏎`. It is only shown, never sent:
every key goes to the command as always. It is noticed when the command has left a line unfinished and
been quiet for a third of a second; a progress bar or a message that does not ask is left as it is.
`ask_bar = 0` in `[style]` keeps the question where the command wrote it.

### Back to the directory before

`Alt+←` goes to the directory you were in before, and `Alt+→` to the one after if you came back: the
directories you went through, as the back and forward buttons of a browser (`cd` runs, so it shows
in the history). On a line with text `Alt+←` and `Alt+→` still move by words. The keys are in
`[keys]` ([see below](#keys-of-brash)).

### sudo before the command

`Alt+S` puts `sudo ` before what is written (and takes it off if it is already there). On an empty line it
brings the last command with `sudo` in front, to read it before pressing `Enter`: it is what `sudo !!` does, but
you see what will run as root. (After a command that failed for lack of permission, brash already offers it in faint
text: `→` takes it.) The key is `sudo` in `[keys]`.

### Effects: the idle screen, glitch and sweep

Optional effects, all off by default (`animations = 0` turns them all off). `brash-config` has them in its own group,
*Effects*, with an example of each that moves. In `brash.conf`, in `[style]`:

* `idle_fx`: after `idle_after` seconds (120) without touching anything, something fills the empty part of the screen (with
  `fixed_bar = 1`). What is written stays where it is, the effect comes in and goes out with a fade, and any key ends it. It is
  one of these, or several apart by commas (`idle_fx = "matrix, hex"`), which take turns every 25 seconds; `all` is every one:

  | `idle_fx` | what it is |
  |---|---|
  | `matrix` | characters that fall, with a tail |
  | `binary` | the same, with zeros and ones |
  | `hex` | rows of hexadecimal bytes that are typed and erased |
  | `rain` | drops of water, the near ones faster, that splash on the last row |
  | `fire` | flames that rise from the last row; `idle_density` is how high |

* `idle_color`: `theme` (the default: the accent and the other colors of the theme), `green` (the green of the films) or one color,
  `"#00ff41"`. The fire has the color of fire unless you give it one. `idle_density`: `low`, `medium` (the default) or `high`: how many columns or rows have something.
* `idle_lock = 1` (off by default): the screen is locked. A key or the mouse asks for the password of your user, in a box in the middle of the screen (with a lock if `icons` is on; the password as dots);
  Enter checks it, as your system does (`unix_chkpwd`, the helper of PAM). If nothing arrives for 5 seconds the effect comes back
  and what was typed is forgotten; a wrong password says so and waits. Esc goes back to the effect. Where `unix_chkpwd` does not
  exist, Enter alone unlocks. It locks brash's screen, not the session: Ctrl+C from outside or another terminal still work.
* `error_glitch = 1`: the command that failed glitches on the bar where it was typed, with its own length, for half a second: pieces of it slide, the colors split in cyan and magenta and it flashes in the color of the error.
* `cd_sweep = 1`: a light runs along the top line of the bar when the directory changes.

Eight themes go with them: `matrix`, `hacker-green`, `amber-crt`, `cyberpunk-2077`, `tron`, `blade-runner`, `outrun` and `vaporwave`.

### Timers, the record and aliases of a machine

* `brash-timer 5m "look at the deploy"` tells you when the time is up, on the bar, in the output and with the bell or the
  notification of `notify`. `brash-timer` alone lists them, `brash-timer stop` takes them away. 90, 30s, 5m and 2h are times.
* `audit_log = 1` in `[style]` adds each command that runs to `~/.local/state/brash/audit.log` (tab-separated: when,
  `user@host`, directory, exit code, time, command). `brash-log [N] [text]` shows the last N lines, those with `text`.
* `brash-alias --host gs "git status -sb"` keeps the alias for this machine only, in `aliases.HOSTNAME` next to `aliases`. Both
  files are read as the shell reads them, so they can be kept in one repository of dotfiles. `brash-alias` marks those of the machine.

### What a program is for

After a program, `Tab` puts first the files it is for (`evince`: PDFs, DjVu and the like; `mpv` and `vlc`: video and audio; `unzip`:
archives; `python`: `.py`; `gcc`: C and C++ sources...), then the directories, and then the rest. A text editor or a pager (`vim`,
`nano`, `less`, `grep`, `cat`...) puts images, PDFs, archives and binaries last. It also works after `sudo`, `env`, `time` and a
`VAR=value`, and an alias is what it runs (`alias e=emacs`: `e` is for text). About 400 programs are known. `[opens]` in `brash.conf` adds yours or changes one, with the extensions that go first and,
with a `!`, those that go last:

```
[opens]
evince = "pdf djvu !png"
```

### Expanding `!!` and company

`!!` (the last command), `!$` (its last word), `!^` (the first argument), `!*` (all of them), `!-2` (two commands ago), `!git` (the last
one that began so) and `^old^new` (the last, with a change) are written out on the line when you press `Enter`, and a second `Enter`
runs it: you read what is going to run, also in `sudo !!`. Inside single quotes or after a `\` they are left alone. `history_expand = 0`
in `[style]` turns it off.

### The history of the project

`↑` goes first through what was run in this repository (or directory, outside one), and then through the rest; `Ctrl+R` begins in
this repository and `Tab` widens it. `history_scope = "all"` in `[style]` makes both go through everything, as before.

### Recipes at hand

`Alt+R` lists the recipes you keep (`recipe add NAME command`); `Enter` puts one on the line, and `Tab` goes from one `{{hole}}` to
the next. The key is `recipes` in `[keys]`.

### An environment variable on the line

`Alt+V` opens the list of variables with what they hold; type to find one and `Enter` puts `$NAME`
on the line. Written after `$HO`, it begins with what you had. What looks like a password or a token
(a name with `TOKEN`, `SECRET`, `PASSWORD`, `KEY`... or a value that [looks like a secret](#hidden-secrets))
shows `••••••`: you can still use it, but not read it.

### Hosts for `ssh`

`Tab` after `ssh`, `mosh`, `sftp` or `ssh-copy-id` offers the hosts of your `~/.ssh/config` (with their
user, address and port) and of `~/.ssh/known_hosts`; after `scp` and `rsync` it offers `host:` for a
path. The hosts you have connected to come first, the latest first, with how long ago (`2d ago`);
the rest follow as they are in the files. It works with `user@` written first, and after options that take a value (`ssh -p 22 `) only
where a host goes.

### Git on a screen of its own

`brash-git` (`Alt+G`) shows the repository you are in, in the way of [magit](https://magit.vc): what is untracked, changed and staged,
the stashes, what is to pull and to push, and the last commits. `Tab` unfolds a file into its pieces, and each piece into its lines,
with the part that changed marked. `?` shows all the keys; the ones for the place you are in are always on the last line.

| Key | What it does |
|---|---|
| `↑` `↓`, `n` `p`, `Space` | line by line; next and previous heading; a page |
| `Tab`, `→`, `←`, `Shift+Tab` | unfold, fold; all the sections |
| `/` | search |
| `s`, `u` | stage and unstage what is under the cursor: a section, a file, a piece. `S` and `U`: everything |
| `v` | choose lines, and then `s`, `u` or `x` works on those alone |
| `x`, `Z` | discard (it asks first); bring back what was last discarded |
| `Enter`, `e` | open the file at that line in your editor, or see the commit or the stash |
| `c` | commit, amend, extend, reword, fixup. The message is written in a box: `Ctrl+S` commits |
| `b`, `m`, `r`, `t`, `z` | branches, merge, rebase, tags, stashes |
| `A`, `V`, `X` | cherry-pick, revert, reset |
| `P`, `F`, `f`, `M` | push, pull, fetch, remotes |
| `l`, `d` | log, differences |
| `L`, `H`, `a` | who wrote each line and the history of a file; pull requests and issues; your AI: review, message, explain |
| `C`, `o`, `B` | go on, skip or abort what is half done; take ours or theirs in a conflict; bisect |
| `i`, `y` | ignore the file; copy the hash, the name... |
| `$`, `!`, `g` | what git was told and what it said; any git command; look again |
| `q` | back, and out |

In a menu, `-` and a letter turns an option on (`c` `-a` `c` commits all the changes), as in magit. `r` on a commit rewords it, squashes
it or drops it without editing a list. What needs a terminal (your editor, a passphrase) is given one. `brash-git log`,
`brash-git commit` and the like open there at once; `Tab` lists them.

| Option in `[style]` | Default | What |
|---|---|---|
| `git_message` | `box` | where a message is written: `box`, with the changes under it, or `editor` |
| `git_recent` | `10` | commits on the first screen (`0`: none) |
| `git_refresh` | `3` | seconds between two looks at what changed outside (`0`: only with `g`) |
| `git_confirm` | `1` | `0` discards without asking (`Z` still brings it back). Deleting a file that git does not know is always asked |
| `git_words` | `1` | mark the part of a line that changed |

**Pull requests and issues** (`H`, or `brash-git prs` and `brash-git issues`). They are read and changed with the program of each site, `gh` for
GitHub and `glab` for GitLab, as whoever you are in it. The list says how the checks and the review of each are; `Enter` shows one with its checks,
its text, what was said and its changes, and `H` on it comments, approves, asks for changes, merges, checks it out or closes it. `H` `n` pushes the
branch and makes a new one, with its title in the first line.

**Who wrote it** (`L` on a file or a piece, `brash-git blame FILE:LINE`, `brash-git history FILE`). Each line with its commit; `Enter` shows it, and `,` the
file as it was before that commit, as many times as you want. `L` `l` is the history of only those lines.

**With your AI** (`a`; see [your AI agents](#your-ai-agents)): `r` reviews what is staged, or the changes if nothing is, and puts its notes under
each line (`x` forgets one); `c` commits with a message it writes in the style of your last ones, and you change; `e` on a commit explains it. In the box of
a message, or of a new pull request, `Ctrl+R` writes it.

### All your repositories

`brash-repos` lists them with their branch, what is not committed (`+` staged, `~` changed, `?` new, `≡` stashes) and what is not pushed (`↑`) or pulled
(`↓`), first those that need you. `Enter` opens one in `brash-git`, `c` goes there, `f` fetches all of them and `p` pulls one if it is a fast
forward. They are the ones of the directories you work in and those beside them, or those in `repos = ~/code ~/work` of `[style]`.

### Your AI agents

brash works with the agents that are installed, `claude`, `qwen`, `agy`, `codex`, `gemini` and `opencode2`, by running their commands. It has no key, talks to no
service and shows no price: it is as if you had run them. **Nothing goes to them until you press the key**, what looks like a password is taken
out, and with `ai_confirm` (on) you see what goes before it does. They are asked without tools and from an empty directory, so they can only answer; and what
they answer never runs by itself.

- `? the ten biggest files here` leaves the command on the line, and says over the bar what it does and what is dangerous in it. `Enter` runs it, as any other; `Esc` stops waiting.
- `Alt+A`, or `brash-why`, explains the last output, and `?` in [block mode](#command-blocks) that of any command. `Enter` puts on the line what it
  proposes, `Tab` chooses another and `a` asks it something more.
- `brash-tell` writes the last output in the agent you have open in another pane of tmux, for you to add what you want and send it. `brash-tell why?` adds
  the words, `brash-tell diff` gives your changes, `brash-tell notes.md` a file, and `brash-tell qwen` chooses which. If none is open, one is opened
  beside. `a` in block mode gives that block.
- `Alt+M`, or `brash-agents`, lists those that are open: `?` waits for you, `⏳` works, `✓` has ended. `Enter` goes to its pane, `t` tells it something and `x` ends it. When
  one waits or ends, brash says so (with a bell, or as `notify` says), unless you have it in front.
- When an agent ends, brash says which files changed while it was open. `brash-touched` shows it, and `x` takes back a piece, or a file on its name;
  `X`, all of it. What you had changed before stays. To know it git makes a copy of the files in a directory of brash's, that is deleted after.
- `brash-try claude,qwen add a dark theme` gives the task to each in a copy of the repository of its own (a worktree, in a branch `try/...`): in tmux in windows
  where you can talk to them, outside it alone, able to change files and not to run commands. `brash-try` shows how they go; `Enter` shows what one did, `k`
  brings it to your repository, staged, and `x` deletes it.
- `brash-chats` lists the conversations that `claude`, `qwen` and `codex` keep, those of this directory first. `/` searches the titles, and `Enter` in the search looks
  inside them too. `Enter` goes on with one where it was.
- `\F{agents}` in a prompt says how many wait, work and have ended, and `\F{ai}` the context of the last conversation here and what `claude` says those of today cost.

How each one is comes from what `claude` writes of itself, and for the others from what is on their pane of tmux: outside tmux they are only "open".

| Option in `[style]` | Default | What |
|---|---|---|
| `ai` | `auto` | who is asked: the first installed, one of them, a command of yours that reads the question from its input, or `0`, nobody |
| `ai_model` | | the model, as that agent calls it (a small one answers sooner) |
| `ai_prefix` | `?` | what a line begins with, and a space, to ask for a command |
| `ai_confirm` | `1` | see what is going to be sent |
| `ai_timeout` | `120` | seconds it is waited for |
| `agent_changes` | `1` | say what an agent changed |
| `agent_notify` | `1` | say that one waits, or has ended |
| `repos` | `auto` | the directories where `brash-repos` looks |

### See before running

While you write `rm`, `rmdir`, `mv`, `cp`, `chmod`, `chown`, `shred`, `truncate`, `unlink` or `git clean`, a box says how many files it
touches, how big they are and which, those that would be overwritten first. The command is not run to know it: brash reads the
line and looks its patterns up (`git clean` is asked with its own `--dry-run`). A line with something it cannot know without running it (`$(...)`) gets no box.

| Option in `[style]` | Default | What |
|---|---|---|
| `impact` | `panel` | `panel`, the box; `line`, a few words at the end of the line; `0`, nothing |
| `impact_rows` | `8` | files in the box at most |
| `impact_commands` | all of them | the commands it looks at, separated by spaces |
| `impact_confirm` | `0` | from this many files on, what deletes needs `Enter` twice (`0`: never) |

### Rehearsing a command

`Alt+Z` runs what is written (or `brash-rehearse COMMAND`) without changing anything: it runs in a copy of the folder, which is the repository or, if there
is none, the directory. When it ends you see which files it would add (`+`), change (`~`) and take away (`−`), and the lines that change in each.

- `Enter` does it for real, with those same files: the command does not run again.
- `Space` leaves a file out, and `a` all of them or none. `←` `→` read the changes.
- `Esc` throws it all away, and puts the command on the line again.

What changed on the disk meanwhile is not written over: it is said. While it runs, the command cannot write anywhere else (your home takes what it writes and
forgets it), has no network and does not see the other programs, so what needs them fails here. Nothing can be done as root.

In Linux it takes user namespaces and overlayfs: some systems and most containers do not allow them, and then it says so and runs nothing. In macOS the folder
is cloned, which takes no room in APFS.

### Seeing the pipes

While you write a line with `|`, a box over the bar says how many lines go through each part, with a bar for each, and the first that come out:

```
┌ pipe · 20 lines ───────────────────────────┐
│   cat src/app.rs  2 770 ━━━━━━━━━━━━━━━━━━ │
│ │ grep fn           115 ━━━━━━━━━━╸        │
│ │ head -20           20 ━━━━━━             │
└────────────────────────────────────────────┘
```

The commands are run to know it, so only those known to do nothing but read are: `cat`, `grep`, `sort`, `cut`, `jq`, `find`, `ls`, `git log`, and `sed` and `awk`
if they are simple. At one that is not (`tee`, `xargs`, `curl`, one of yours) it stops, and says that it runs `only with ⏎`. Each has about a second and a few MB; a
`+` says that there was more. `pipe_view = 0` turns it off, and `pipe_rows` is how many lines are shown.

### Numbers as sliders

With the cursor on a number, or near one, `Alt++` takes it: `←` `→` move it one by one, `↑` `↓` ten by ten, and `Tab` goes to the next one. `Enter` leaves it as it is and
`Esc` as it was. The options that have limits keep to them: `-crf`, `--quality`, `--jobs` (your processors), `--port`...
### Sums on the line

A line that begins with `=` is a sum, and its result shows as you write it. `Enter` prints it, `→` puts it on the line, and `ans` is
the last one.

| You write | You get |
|---|---|
| `= 1920*0.75` | `1440` |
| `= 3GB / 12MB/s` | `4 min 10 s` |
| `= 100Mbps to MB/s` | `12.5 MB/s` |
| `= 1h 30min + 45min` | `2 h 15 min` |
| `= 0xff`, `= 255 to hex` | `255`, `0xff` |
| `= 200 - 10%` | `180` |
| `= sqrt(16) + max(1, 5, 3)` | `9` |
| `= 10 km in mi` | `6.2137 mi` |

| Option in `[style]` | Default | What |
|---|---|---|
| `calc` | `1` | `0` turns it off |
| `calc_prefix` | `=` | what begins a sum |
| `calc_decimals` | `4` | decimals at most |
| `calc_kb` | `1000` | what a KB is: `1000` or `1024` bytes (a KiB is always 1024) |
| `calc_copy` | `0` | `1`: `Enter` copies the result too |

### Pictures in the list of `Tab`

An image (PNG, JPEG, GIF, WebP, BMP) that you choose in the list of `Tab` is shown next to it, with its size. In kitty, Ghostty,
WezTerm and iTerm2 it is the picture itself; in the others, blocks of color. Inside tmux the picture needs
`set -g allow-passthrough on` and kitty or Ghostty outside; without them, blocks. `images` is `auto`, `kitty`, `iterm`, `blocks` or `0`
(off), and `image_rows` how tall it may be (14).

### What is in a file

Next to the list of `Tab`, brash shows what is in the file or folder chosen. `Alt+I`, or `brash-peek FILE`, shows all of it on a screen of
its own: `↑` `↓` move, `←` `→` go to the files beside it, `Enter` goes into a folder and `Backspace` out of it, `e` opens your editor, `q` leaves.

| Name in `previews` | What is shown |
|---|---|
| `text` | the first lines, with the colors of the language, and how many there are |
| `dirs` | what is in the folder, how much it takes, and its git branch |
| `archives` | the names in a `.zip`, `.tar`, `.tar.gz`..., and whether it would leave them loose. `.xz`, `.bz2` and `.zst` need their program; `.7z` and `.rar`, `bsdtar` |
| `tables` | the first rows of a CSV or TSV, in columns |
| `data` | the keys of JSON, YAML and TOML, and what is in them if there is room |
| `markdown` | with its titles, lists and code as they are meant to look |
| `logs` | the end, and how many errors and warnings there are |
| `binaries` | for which machine a program is, what it needs and who built it; of others, the first bytes |
| `certs` | whose a certificate is and how many days it has left. Of a private key, only its kind |
| `pdf` | the first page: drawn in kitty, Ghostty, WezTerm and iTerm2, as text in the others (needs `poppler`) |
| `svg` | the drawing (needs `rsvg-convert` or `resvg`) |
| `video` | a moment of it, its size and how long it lasts (needs `ffmpeg`) |
| `audio` | title, artist, album and cover |
| `fonts` | how its letters look |

| Option in `[style]` | Default | What |
|---|---|---|
| `previews` | `all` | `all`, `0`, or some of those names |
| `preview_rows` | `14` | rows of text at most |
| `preview_secrets` | `0` | `1`: show also what is in files like `.env`, `.netrc` or a kubeconfig |

Passwords in other files are covered with dots. It is all done apart, so `Tab` never waits for it. `images` and `image_rows` rule the
drawings; with `images = 0` there is only text.

### tmux

Where brash runs in tmux it works with it:

- The window is named after the running program (`tmux_title`); a long command that ends while you are in another window marks it
  (`◆ ✓ make`) until you come back (`tmux_done`).
- `brash-win [-d] [-n NAME] [DIR]` opens a tmux window in this directory (or `DIR`); `-d` does not go to it.
- `brash-send [-n] TARGET TEXT` types TEXT and `Enter` in another pane or window (`-n`: no `Enter`), and `brash-send -o TARGET [N]`
  pastes the output of the last command (or of the Nth). `Tab` lists the panes, with what runs in each.
- `Tab` after `tmux ... -t` (or `-s`) lists the sessions, windows or panes that the command takes: `select-window`, `kill-window`,
  `move-window`, `select-pane`, `kill-pane`, `send-keys`, `capture-pane`, `swap-pane`...
- **The windows on the bar.** `tmux_windows = under_center` (or another place: see below) writes the windows of the session on the bar, the
  current one highlighted: `1 brash · 2 make ⏳ · 3 test ✗`. `⏳` says that something is running there, `✗` that its last command failed, and `✓` that a
  long one ended well while you were in another window. A click goes to a window, and `Alt+3` goes to the window 3. Off by default, because
  tmux has a line of its own (`set -g status off` in `tmux.conf` hides it).
- **`brash-panes`** (`Alt+W`) lists the panes of all the sessions that have brash: what each runs and for how long, or how its last command went and
  when. The last lines of the one chosen are shown below; `Enter` goes to it, and typing filters.
- **`brash-beside COMMAND`** (`Alt+X`, with the line you have written) runs it in a pane beside, with your aliases, your exported variables and this
  directory, and brash goes on with other things. How it went comes back to your bar (`beside: ✓ make test · 12s`). The pane closes if it went well
  and stays if it failed, until `Enter`.
- **`brash-grab TARGET [N]`** brings the output of the last command (or of the Nth) of another pane, as if it had been printed here: to
  search it, compare it (`brash-side`) or filter it (`| grep x`). All of it comes, also what is off its screen. Of a pane without brash, what is on its
  screen and some lines above it.
- `\F{tmux}` in a prompt writes `session:window`, and `\F{windows}` the windows, wherever you want them.
- In narrow panes, `compact_below = 80` makes the bar smaller by itself.

For the other panes to know, each brash leaves in tmux (a hidden variable, `BRASH_STATE_` and the number of its pane) the command that runs, its directory and how it went. What
looks like a password is hidden in it, and of a command typed with a space before it only the program is told. `tmux_state = 0` tells nothing.

All of it is set in `[style]` (or with `brash-config tmux`):

| key | default | what it does |
|-----|---------|--------------|
| `tmux_title`, `tmux_mark`, `tmux_done` | `1`, `◆`, `1` | the name of the window, what goes before it, and `✓` or `✗` in it when a long command ends out of sight |
| `tmux_state` | `1` | tell the other panes what this one does |
| `tmux_windows` | `0` | where the windows go on the bar: `above_`, `under_`, `top_` or `bottom_` with `left`, `center` or `right` (after what is there already); `0`: nowhere |
| `tmux_windows_format` | `{index} {name} {state}` | how each is written |
| `tmux_windows_separator` | `" · "` | what goes between two |
| `tmux_windows_states` | `⏳ ✓ ✗` | running, ended well, failed (`-`: nothing) |
| `tmux_windows_max` | `9` | how many at most, around the current one (`0`: all) |
| `tmux_windows_every` | `2` | seconds between two looks at them |
| `tmux_windows_click` | `1` | a click goes to a window |
| `tmux_windows_keys` | `alt` | what is held with a number to go to that window: `alt`, `ctrl+alt` or `none` |
| `tmux_panes_all` | `0` | `1`: `brash-panes` has the panes without brash too |
| `tmux_beside` | `right` | where a line runs beside: `right`, `left`, `below`, `above` or `window` |
| `tmux_beside_size` | `40%` | how big its pane is (or a number of columns or rows) |
| `tmux_beside_keep` | `failed` | its pane stays if it `failed`, `always` or `never` |
| `tmux_beside_tell` | `bar` | where you are told how it went: `bar`, `output` or `both` |
| `tmux_grab_lines` | `200` | lines above the screen that `brash-grab` takes of a pane without brash |

The keys are `panes` and `beside` in [`[keys]`](#keys-of-brash).

### Running a command again and again

`brash-every [TIME] COMMAND` runs it again every `TIME` (`5`, `5s`, `500ms`, `2m`; 2 seconds if you
say nothing) and says under the bar, after each run, if the output **changed** (`changed: +2 −1`) or is
the same. `Esc` on an empty line (or `brash-every stop`) ends it. Unlike `brash-watch`, which waits for
a file to change, this one goes by the clock.

### Slower than usual

A command that takes much longer than the times before says so next to its result: `✓ 40s · usually 12s (3.3× slower)`. `slow_note` is
how many times its usual time it has to take (`2`), and it has to be at least two seconds more. `0` never says it.

### What is not as the last time

When a command runs again in the same directory, what is not as the last time is lit as it comes: whole lines that are new, or only the words that changed. Its
result says how much: `✓ 80ms · 2 other than last time, 1 gone`. If all of it is different, nothing is lit. The last outputs are kept in memory, never in a file, and go
away with brash. `remember_output = 0` turns it off; [`brash-diff`](#compare-share-and-watch) shows the differences line by line.

### The colors of a build

What `make`, `cmake`, `ninja`, `gcc`, `clang`, the linker, `ctest` and other compilers (Go, Java, Rust, Fortran, C#, TypeScript...) print has colors that say what each piece is:

* the place (`src/a.c:3:4`) in the `path` color, `error`, `warning` and `note` each in its own, and the marks under the source (`^~~~`) in that of what they are about;
* in the commands that `make` shows, the compiler, the source and what comes out are seen, and the options are faint;
* how far it is (`[ 45%]`, `[3/10]`), what is being built, and what was found or not when it was configured;
* `make: *** ... Error 1`, `undefined reference to` and the tests that failed in red; what is only passing by (`Entering directory`) faint.

A line is read for its form, not for its words: `-Werror`, `error_handler.o` and `0 errors` are not red. What the compiler colors itself stays as it is. It is known by the
command, or by what is printed (`./build.sh`, a log). `build_colors = 0` turns it off.

### The heat of the numbers

Sizes (`4.2G`), times (`350ms`, `2m03s`) and, in programs like `df` and `docker`, percentages have a color that goes with how much they are, from faint to the red of the
theme. What has a color of its own keeps it. `heat = 0` turns it off.

### Where a file comes from

`brash-origin report.pdf` says which command made it, when, in which directory, and from which files, and which command made each of those:

```
~/work/report.pdf
  ✓ python make.py --output=report.pdf clean.csv
  2 d · in ~/work · took 1.2s
  from
  └─ ~/work/clean.csv
     3 d · sort data.csv > clean.csv
     └─ ~/work/data.csv
```

`brash-origin --again report.pdf` puts that command on the line, and `brash-origin` alone lists the files that are known.

After each command that may write, brash looks for a moment at the directory it ran in, and at what is on its line, for files that changed. If the command does not name
the file it is said, since another program may have made it. It is kept in `~/.local/state/brash/origins`, that only you can read, without passwords; a command typed with
a space before it is not kept. `origins = 0` turns it off.
### Telling you when a command ends

A command that takes more than `notify_after` seconds (30 if you say nothing) and ends **while the
terminal is not the window in front** (it needs a terminal that reports focus: most do, tmux if you
have `focus-events on`) is told with `notify`:

* `bell` (the default): the terminal's bell, which marks the tab or the window in most;
* `osc`: a desktop notification, in the terminals that take OSC 9 (kitty, WezTerm, iTerm2, Ghostty...);
* `command`: runs your `notify_command`, with `$BRASH_TITLE`, `$BRASH_BODY`, `$BRASH_CODE` and
  `$BRASH_COMMAND` in its environment (`notify-send "$BRASH_TITLE" "$BRASH_BODY"`);
* `0`: never.

`notify_when = always` tells even with the terminal in front. `brash-notify COMMAND` runs one
command that tells when it ends, however short; `brash-notify` alone does it for the next one.

### Short names for long commands

A long command that worked and that you have run four times is offered as an alias: the line takes
`brash-alias gs git status -sb` (the name is made from the initials of its words) and `→` or `Enter`
keeps it. `brash-alias NAME COMMAND` makes one by hand, `brash-alias` lists them and `brash-alias -d NAME`
removes one. They are kept in `aliases` next to `brash.conf`, written as the shell reads them
(`alias gs='git status -sb'`), and the shell that stays started reads that file too.
`suggest = 0` stops the offers.

### Pasting with care

A paste goes on the line and never runs by itself. Now brash also reads it: if a line has something
dangerous (`rm -rf`, `curl … | sh`, `sudo`, `dd` to a device, `git push --force`, `chmod 777`, `DROP
TABLE`…) it says which line under the bar, and **the first `Enter` does not run it**: it asks for a second
one. A paste of several lines says how many there are, and control characters taken out of it are
counted. `paste_check = 0` in `[style]` turns it off.

### Keys of brash

`[keys]` in `brash.conf` changes the keys of these actions (`none` takes one off the keyboard):

```ini
[keys]
cd_back = "alt+left"
cd_forward = "alt+right"
variables = "alt+v"
jobs = "alt+j"
history_up = "alt+up"                             # ↑ through the commands that begin like the line ("up": the arrow alone)
history_down = "alt+down"
panes = "alt+w"                                   # the panes of tmux with brash (only inside tmux)
beside = "alt+x"                                  # run the line in a pane beside (only inside tmux)
git = "alt+g"                                     # brash-git
clips = "alt+k"                                   # what was copied before
ports = "alt+n"                                   # which program has each port
why = "alt+a"                                     # your AI explains the last output
agents = "alt+m"                                  # the AI agents that are open
rehearse = "alt+z"                               # try the line apart (brash-rehearse)
knob = "alt++"                                   # move the number under the cursor with the arrows
peek = "alt+i"                                    # what is in the file chosen in the list, or under the cursor
```

A key is its modifiers (`ctrl`, `alt`, `shift`) and a name, joined with `+`: `alt+left`, `ctrl+shift+k`,
`alt+,`, `f5`. A letter alone would be text you type, so it needs `ctrl` or `alt`. Two actions on one
key are reported at startup. They are also in the [palette](#the-palette) with the key you gave them.

### Saving the session

`brash-save FILE` writes the blocks you marked with `x` (with no marks, every command that worked),
and the name says what it is:

* `.sh`: a script with the commands;
* `.md`: each command and its output, step by step;
* `.cast`: a recording that `asciinema play` shows, with the commands typed and their output (made
  from what brash remembers: the timing is not the exact one). Each command has a marker, to jump from
  one to the next, and a pause after it to read what came out (longer for a longer output).

It never writes over a file that is there. Secrets are [hidden](#hidden-secrets).

### The session as a script

`brash-script [FILE]` shows the commands of the session, or of the last day with `t`, and beside them the script they make. Those that failed, those that ran again later and those
that only looked at something are left out until you take them with `Space`. It adds the `cd` between directories, and what is written again and again becomes a variable (`v`
turns that off). `Enter` writes it (`session.sh` if you gave no name; nothing is written over) and `c` copies it. Passwords are written as `••••`.

### The river and the sky

`brash-river` is the day as a river: a row for each hour, higher where something ran, with the color of its project, and red where it failed. The arrows, or a click, go from a
command to the next; `f` to the next that failed, `p` and `n` to another day, and `Enter` puts it on the line.

`brash-sky` shows the commits of all the branches as stars (the last 1500): time goes from left to right, each branch has its color, a merge is `◆` and the head `★`. Yours shine more.
`←` `→` follow a branch, `↑` `↓` go to another, `m` to your next commit, `b` to the next with a name, and `Enter` shows it in `brash-git`.
### Compare, share and watch

Each works from the [block](#command-blocks) keys, or as a command on the last one that ran:

* `brash-diff list` numbers the earlier runs of the last command and `brash-diff N` compares with the Nth of them.
* `brash-diff`: what changed in the output since the run before of the same command (`-` gone,
  `+` new);
* `brash-share`: a picture of the command and its output, with its colors, written as
  `brash-NUMBER.svg` in the current directory. The SVG text is copied too, to paste it where SVG
  is taken (an editor, a drawing program); `brash-share md` copies Markdown instead.
  Nothing is sent anywhere;
* `brash-watch [command]`: run it (or the last one) again every time a file under the current
  directory changes. `Esc` on the empty line stops, and so does running something else. Hidden
  files and `target`, `node_modules`, `build`, `dist` are not looked at, nor more than 5000 files;
  what changes while the command is running is not seen.

They need what the command printed: full-screen programs leave nothing.

#### Hidden secrets

In what is made to be shared (`brash-share`, `m` and `s` on a block, `brash-save`), what looks like
a password or a token is written as `••••`, and brash says how many it hid: values of `password=`,
`token:`, `api_key=` and the like, `--password x`, the password of `https://user:pass@host`,
`Bearer` headers, well known key formats (GitHub, GitLab, AWS, Google, Slack, JWT...) and private
keys. It goes by their shape, so **look at what you pass on**. `c`, `y` and the mouse copy things as
they are. `hide_secrets = 0` in `[system]` turns it off.

![brash-diff, brash-watch, recipes and z](docs/img/actions.gif)

### Searching the output

`Alt+/` searches what the commands printed: write, and every match is marked, with the one you are
at in the theme's warning color and the screen scrolled to it. The bar says which it is, counting
from the newest (`find 2/7:`).

| Keys | Action |
|---|---|
| `↑`, `Enter`, `Alt+/` | the match before (older) |
| `↓` | the match after (newer) |
| `Tab`, `Shift+Tab` | the first match of the command after (before): from command to command. The bar says how many commands have it (`find 2/7 in 3 commands:`) |
| `Esc`, `Ctrl+G` | back to the line |

Small letters match capitals too; a capital in what you write asks for the case as it is. Begin with `re:` for a regular expression (`re:error \d+`). It needs
`fixed_bar`, and looks in what brash remembers (the last `scrollback_lines` lines): not inside
folded blocks, and a match cut in two by the end of a row of the screen is not marked.

### Opening files and addresses

A plain **click** (without moving the mouse) on a web address, a path that exists, an e-mail, an IP
address (`10.0.0.1:8080`), a UUID or a commit hash in the output copies it, and the bar says
`Copied ...`. It needs brash to do the selecting (`selection`, with `fixed_bar`). What can be copied
this way has the color of the theme's `path` key, to tell it from the rest (text that a program colored
itself stays as it is); `mark_copyable = 0` in `[style]` turns that off.

`Ctrl`+click on the output (with `fixed_bar`):

* on a **file** that exists, `src/ui.rs` or `src/ui.rs:42:7`, opens it in [your editor](#the-editor)
  at that line. Relative names are looked for from the current directory;
* on a **web address**, opens it in the browser. Over `ssh`, or without a desktop, it is copied;
* on a **timestamp, base64 or a JWT**, [says what it is](#decoding).

Some terminals keep `Ctrl`+click for themselves and never send it to the program.

### Progress

While a command runs, a percentage it keeps rewriting (`pacman`, `yay`, `git`, `curl`, the
`45/120` of `cargo`) fills the upper line of the bar, and is written after the command. Terminals
known to show it on their tab or icon (Windows Terminal, WezTerm, Ghostty, ConEmu; not through
tmux) are told too. `progress = 0` in `[style]` turns it off. Full-screen programs have the whole
screen, so there is no bar to fill.

A command that has worked before and usually takes five seconds or more says how long it usually
takes, and how much is left (`usually 2m10s · 40s left`), going by the times it ran, in this
directory if it did. `progress = 0` turns that off too.

### The screen

* The output of commands starts at the top of the terminal and goes down; when it reaches
  the bar the text scrolls up into the scrollback.
* After `clear` (or at startup) the bar sits at the bottom and new output fills the screen
  from the top.
* Resizing the window repaints everything from brash's own record, with no duplicated lines.
* **A bar that stays still: `[system] fixed_bar`, on by default.** brash takes the wheel and
  scrolls only the output above the bar; the bar, with the rows above and under it, does not
  move. To leave the wheel, the selection and the scrollback to the terminal (the bar then
  scrolls away with the text):

  ```ini
  [system]
  fixed_bar = 0
  ```

  | You do | What happens |
  |---|---|
  | Wheel up / down | the output scrolls three rows per notch; a `↓ N` mark in the corner says how many rows you are above the end |
  | `Shift+PageUp` / `Shift+PageDown` | the same, a page at a time |
  | Type, paste, run a command, `clear`, resize the window | back to the end of the output first |
  | Output arrives while you look at old lines | it waits, and shows when you are back at the end |
  | `vim`, `less`, `emacs`, `ssh`... | they get the mouse while they run |

  It scrolls the last 20000 lines brash has printed (`scrollback_lines` keeps more). The price
  is the mouse: with it taken by brash, the terminal's own scrollback no longer moves with the
  wheel (`tmux` copy mode still works), and **selecting text** works as the next paragraphs say.
  The terminal must report the wheel (every common one does); if yours does not, or you prefer
  its own selection, set `fixed_bar = 0`.

  **Selecting and copying.** In the terminals that are known to take a copy sent by a program
  (kitty, WezTerm, Alacritty, foot, Ghostty and Windows Terminal), brash selects by itself:

  | You do | What happens |
  |---|---|
  | Drag | the text is marked and, on release, **copied to the clipboard** (and to the primary selection, for the middle click) (`Copied N characters` appears under the bar) |
  | Double click | the word under the pointer is copied |
  | Triple click | the row is copied |
  | Drag, with the wheel turned meanwhile | the selection goes on through what is off screen |
  | Middle button | pastes, on the line, what brash copied last (the terminal's own primary selection cannot be read from here) |
| Click on the branch (`\g`), the remote (`\o`), the tag (`\L`), the private (`\i`) or public (`\I`) IP or the directory of a `bar_*` prompt | that value is copied (the directory whole, not as `~/..`) |
| Click on the output of a segment (`\x{name}`) | copied only if the segment is named in `copy` in `[segments]` ([section 10](#10-custom-segments)); none is by default |
| Any key, a new command, new output | the mark goes away |

  A line that the screen wrapped is copied as one line. The copy travels as an OSC 52
  sequence, so it also works over `ssh`. Inside tmux, brash selects when `tmux show -gv set-clipboard` says `on` (tmux's default, `external`, does not pass a program's copy on); `selection = 1` skips that check. For the middle button (the primary selection) tmux needs `set -g allow-passthrough on` (tmux 3.3 or later), because brash sends that part wrapped for tmux to hand it over as it is. In other terminals (GNOME Terminal, Konsole, Apple's
  Terminal, xterm...) brash does not select: the mouse tries to drag, and brash says `Hold Shift
  to select text` under the bar (not more than once every 30 seconds; `select_hint = 0` turns
  that off), and `Shift`+drag is the terminal's own selection. `selection = 1` makes brash
  select in any terminal (iTerm2 needs "Applications in terminal may access clipboard" turned
  on, and tmux `set -g set-clipboard on`; without that nothing is copied), `selection = 0` never.

---

## 4. Configuration file

brash reads **`~/.config/brash/brash.conf`** (or `$XDG_CONFIG_HOME/brash/brash.conf`). The
file is optional: with no file, or with every line commented, brash uses its defaults.

The installer leaves you a copy with everything commented out, and `brash --dump-config`
prints the one that belongs to your version. Uncomment what you want to change.

```ini
# a comment: from # to the end of the line, unless the # is inside quotes
[system]
shell = "/bin/zsh"

[style]
theme = "dracula"
bar_command = "❯ "
```

Rules:

* **Sections**: `[system]`, `[keys]`, `[segments]`, `[style]`, one `[bar.NAME]` for each
  [bar of your own](#bars-of-your-own-and-shifttab), and the color sections `[colors]`, `[git]` and
  `[prompt]` (see [section 9](#9-themes-and-colors)).
* **Values** may be written `key = value`, `key = "value"` or `key = 'value'`. Use quotes
  when the value has `#`, or leading/trailing spaces.
* Keys and section names are case-insensitive.
* **Anything wrong is reported**, with its line number, below the logo when brash starts
  ([section 11](#11-problems-in-the-configuration)). Nothing is dropped silently, and brash
  always starts.

### `[system]`

| Key | Default | Meaning |
|---|---|---|
| `shell` | `$SHELL` | The shell commands run with: a path (`/bin/zsh`) or a name found in the `PATH` (`fish`). `~` is expanded. |
| `persistent_shell` | `1` | `1` or `0`: with bash or zsh (other shells run each command apart), [one shell runs every command](#the-persistent-shell-and-its-jobs): variables, functions and jobs stay. |
| `shell_ready` | `1` | `0` or `1`: when each command runs in a shell of its own (`persistent_shell = 0`, or fish), the next one is opened while you type, so the command starts in about half the time. |
| `hide_secrets` | `1` | `0` or `1`: [hide what looks like a password or a token](#hidden-secrets) in what is made to share. |
| `notify` | `bell` | How a [long command that ends](#telling-you-when-a-command-ends) elsewhere is told: `bell`, `osc`, `command` or `0`. |
| `notify_after` | `30` | Seconds that make a command long; `0` never. |
| `notify_when` | `away` | `away`: only with the terminal not in front; `always`. |
| `notify_command` | *(none)* | What `notify = command` runs, with `$BRASH_TITLE`, `$BRASH_BODY`, `$BRASH_CODE` and `$BRASH_COMMAND`. |
| `editor` | `$VISUAL`, `$EDITOR`, `vi` | What [opens the line and outputs](#the-editor), and files with `Ctrl`+click. |
| `fixed_bar` | `1` | `1`: **the bar stays still while the output scrolls.** The mouse wheel (and `Shift+PageUp` / `Shift+PageDown`) scroll the output above the bar, and the bar with the rows above and under it does not move; any key, a new command or a window resize bring the output back to its end, and output that arrives while you are looking at older lines waits (a `↓ N` mark in the corner says how far up you are). It keeps what has been printed in memory (the last 20000 lines). The price: brash takes the mouse from the terminal, so the terminal's own scrollback does not scroll and text is selected by brash itself where the terminal takes the copy (`selection`), and with `Shift` held (or `Alt` in some terminals) elsewhere. Full-screen programs (`vim`, `less`, `emacs`) get the mouse back while they run. With `0` the mouse stays with the terminal: the wheel scrolls its scrollback (the bar with it) and text is selected as usual. |
| `auto_upgrade` | `1` | `0` or `1`: at startup, look for a newer release and install it in the background, telling how it goes at the right of the command line. `0` leaves that to you: run `brash-update`. In a brash from a package, cargo or the source it has no effect, and writing `auto_upgrade = 1` there is reported at startup ([Update](#update)). |
| `update_notice` | `1` | `0` or `1`: at startup, when a new release is not going to be installed, say faintly that there is one ([Update](#update)). `0` does not even look. |
| `select_hint` | `1` | `0` or `1`: with `fixed_bar`, when the mouse tries to select text in a terminal where brash does not do it, say under the bar that `Shift` is needed (at most every 30 seconds). |
| `selection` | `auto` | With `fixed_bar`, who selects text with the mouse: `auto` (brash does, in the terminals known to take the copy: kitty, WezTerm, Alacritty, foot, Ghostty, Windows Terminal), `1` (brash does, in any terminal) or `0` (never: `Shift`+drag). Copying is done by the terminal through OSC 52, which iTerm2 and tmux only accept if told to. |
| `scrollback_lines` | `20000` | With `fixed_bar`, how many lines of output brash keeps to scroll back to. It can only be raised: less than 20000 is refused with a warning; the most is 1000000 (each line takes memory). |
| `history_file` | `~/.brash_history` | Where the history is kept. `~` is expanded; the directory is created (mode `0700`) if it does not exist; `""` keeps **no history at all**. It is brash's own file, one command per line: do not point it at your shell's `$HISTFILE` (zsh writes another format into it, and the two would spoil each other). |
| `history_size` | `2000` | How many commands are loaded and kept; the file is shortened to them when it holds more than twice as many. `0` keeps none. |
| `cmd` | *(none)* | A command run **once when brash starts**, right after the logo. Only its output is shown: no line before it, no result line after it (no time, no `✓`/`✗`), and it is not added to the history or to `\?`/`\R`. Use it for things that print and end, such as `fastfetch`, `date`, `fortune` or a status script. `cd ~/work` and `export NAME=value` also work and print nothing. It is not for full-screen programs (`vim`, `htop`). |

### `[segments]`

Your own commands, to show their output in any prompt (`kube = "kubectl config current-context"`
is `\x{kube}`), `ttl` (seconds a result is reused) and `copy` (the segments a click copies). See
[section 10](#10-custom-segments).

### `[style]`

| Key | Default | Meaning |
|---|---|---|
| `mode` | `full` | The bar brash starts with: how much of it is shown (`full`, `simple`, `minimal` or `empty`, [section 5](#5-the-bar-modes-and-rows)), or the name of a [bar of your own](#bars-of-your-own-and-shifttab). |
| `show_banner` | `1` | `0` or `1`: print the logo at startup. |
| `banner` | built-in logo | A file printed instead of the built-in logo ([section 8](#8-the-logo-and-the-banner)). |
| `logo_fx` | `scroll` | Entrance animation of the logo: `none`, `scroll`, `scroll_right`, `reveal`, `lines`, `type`. |
| `logo_fx_ms` | `700` | How long the animation lasts, 50-5000 ms. Any key skips it. |
| `command_preview` | `1` | `0` turns off the suggestion shown, faintly after the cursor, for the rest of the command: what `Tab` would complete, or the last similar command of your history ([section 3](#3-using-brash)). |
| `tmux_title` | `1` | `0` or `1`: inside tmux, name the window after the program brash is running (`◆ emacs`, and `◆ brash` while it waits). tmux must have `automatic-rename` on, as it has by default, so a window you named keeps its name. |
| `tmux_mark` | `◆` | What goes before that name, to tell that the window is in brash. `""` for nothing. |
| `tmux_done` | `1` | `0` or `1`: inside tmux, a command that takes longer than `notify_after` and ends while its window is not the one in front puts how it went in the name of the window (`◆ ✓ make`, `◆ ✗ make`) until you are back in it (any key, or the window in front again). |
| `tmux_state`, `tmux_windows...`, `tmux_panes_all`, `tmux_beside...`, `tmux_grab_lines` | | The rest of what brash does with tmux: they are in [their own table](#tmux). |
| `bar_shape`, `bar_shape_fill`, `bar_shape_rows`, `bar_shape_gap` | `none` | [Blocks of color](#blocks-of-color) for what is around the bar. |
| `pipe_view`, `pipe_rows` | `1`, `6` | [what goes through the pipes](#seeing-the-pipes) of the line, and how many lines of it |
| `build_colors` | `1` | `0` or `1`: [the colors of a build](#the-colors-of-a-build): `make`, `cmake`, `gcc`, `clang`... |
| `remember_output`, `heat`, `origins` | `1` | light [what is not as the last time](#what-is-not-as-the-last-time); [heat of the numbers](#the-heat-of-the-numbers); keep [where files come from](#where-a-file-comes-from) |
| `bar_mood` | `0` | the lines of the bar lean to a color, very slowly: `load` (yellow when the machine is busy), `hour` (cold at night, warm at sunrise and sunset), `result` (red after a failure, for 45 seconds) or `all` |
| `frame` | `0` | [a frame](#a-frame-around-the-terminal) around the terminal: `lines` (above and below) or `full`. It needs `fixed_bar` |
| `frame_progress` | `1` | it fills up as the command advances |
| `frame_state` | `1` | red after a failure and for root, the warning color over ssh |
| `frame_below` | `80` | narrower than these columns there is none |
| `frame_tmux` | `1` | in the panes of tmux too; `0`: not there |
| `frame_top_left`, `_center`, `_right`, `frame_bottom_left`, `_center`, `_right` | nothing | what is written on it, with the tokens of the prompts |
| `git_...`, `impact...`, `calc...`, `images`, `image_rows`, `preview...`, `clip_history`, `slow_note` | | Each with what it sets: [git](#git-on-a-screen-of-its-own), [see before running](#see-before-running), [sums](#sums-on-the-line), [pictures](#pictures-in-the-list-of-tab), [what is in a file](#what-is-in-a-file), [copies](#what-you-copied-before), [slower than usual](#slower-than-usual). |
| `compact_below` | `0` | Columns. In a terminal or tmux pane narrower than this the bar takes `compact_mode` (it is the whole again when it grows). `0`: never. |
| `compact_mode` | `simple` | What the bar shows when it is that narrow: `simple`, `minimal` or `empty` (never more than `mode` says). |
| `ssh_border` | `0` | `0` or `1`: the lines of the bar are in the warning color while brash runs in an SSH session (`$SSH_CONNECTION` or `$SSH_TTY`), so that you can tell the machine at a glance. |
| `history_panel` | `1` | `0` or `1`: `Ctrl+R` opens the [history panel](#the-history-panel); `0` keeps the incremental search of readline. |
| `completion_from` | `auto` | Who [`Tab`](#completing-with-tab) asks for options and subcommands: `auto` (fish if installed, else bash-completion), `fish`, `bash` or `none`. |
| `completion_keep` | `1` | `0` or `1`: the fish that `Tab` asks stays open for the next time (about 15 MB of memory), so it answers sooner. |
| `completion_anywhere` | `0` | `0` or `1`: if no name begins with the word, [`Tab`](#completing-with-tab) offers those that have it inside. |
| `completion_accept` | all but letters and numbers | The characters that [take a proposed completion](#completing-with-tab); `none` for none. |
| `highlight` | `1` | `0` or `1`: [colors as you type](#colors-as-you-type). |
| `suggest` | `1` | `0` or `1`: after a failure, [offer what you meant](#did-you-mean) (and short names for commands you repeat). |
| `mark_copyable` | `1` | `0` or `1`: addresses, paths, e-mails, IPs, UUIDs and hashes in the output, which a click copies, are shown in the `path` color. |
| `ask_bar` | `1` | `0` or `1`: [a question that a running command asks](#questions-that-a-command-asks) goes to the bar, highlighted, with what can be answered. |
| `paste_check` | `1` | `0` or `1`: [read what you paste](#pasting-with-care) for what is dangerous in it. |
| `progress` | `1` | `0` or `1`: show on the bar the [percentage](#progress) a running command prints. |
| `shift_tab_mode` | `1` | `0` or `1`: `Shift+Tab` goes to the next [bar](#bars-of-your-own-and-shifttab). |
| `cycle` | the modes, then your bars | The bars `Shift+Tab` goes through, by name. |
| `bottom_margin` | `0` | Empty rows left under the bar (and under its `bar_under_*` row), 0 to 10. With `0` the bar ends on the last row of the terminal. Completions float above the line and take no row. |
| `theme` | `default` | A built-in theme name or a `NAME.theme` file ([section 9](#9-themes-and-colors)). |
| `bar_command` | `$ ` (`# ` for root) | The prompt in front of what you type. |
| `bar_command_right` | *(none)* | Text at the right end of the line you type on. |
| `bar_top_left` `bar_top_center` `bar_top_right` | *(none)* | Text drawn on the bar's top line. |
| `bar_bottom_left` `bar_bottom_center` `bar_bottom_right` | *(none)* | Text drawn on the bar's bottom line. |
| `bar_above_left` `bar_above_center` `bar_above_right` | depends on `mode` | A row above the bar. |
| `bar_under_left` `bar_under_center` `bar_under_right` | depends on `mode` | A row below the bar. |
| `command_history` | `\m \w\G \M \c` | The line printed when a command starts ([section 7](#7-the-lines-around-a-command)). |
| `command_result` | `  \K  \R` | The line printed when it ends. |

All the `bar_*`, `command_history` and `command_result` values are **prompts**
([section 6](#6-prompts-and-tokens)). An empty value (`bar_above_left = ""`) means "nothing
here" and overrides a default.

---

## 5. The bar: modes and rows

From top to bottom, the live area at the bottom of the terminal has these parts:

```
 above row     bar_above_left          bar_above_center          bar_above_right
 top line      ──bar_top_left──────────bar_top_center────────────bar_top_right──
 the command   bar_command  what you type…                       bar_command_right
 bottom line   ──bar_bottom_left───────bar_bottom_center─────────bar_bottom_right──
 under row     bar_under_left          bar_under_center          bar_under_right
 (completions take none of these rows: they float over the output, above the line)
```

Each of the three positions (left, center, right) of every row is its own prompt. A row
exists only if one of its prompts is not empty, and the bar grows by that row.

### Modes

`mode` chooses how much of this is shown. The default is `full`.

brash starts in that mode, and **`Shift+Tab` changes it** while it runs
([bars of your own](#bars-of-your-own-and-shifttab)).

| Mode | What you get |
|---|---|
| `full` | Everything: above row, both lines of the bar, under row. |
| `simple` | No bottom line and no under row: the above row, the top line and the command line. The bar sits closer to the bottom. |
| `minimal` | The above row and the command line. No lines, no under row. |
| `empty` | Only the command line. Not recommended: nothing else is ever shown. |

**`full`**

![full mode](docs/img/full.svg)

**`simple`**

![simple mode](docs/img/mode-simple.svg)

**`minimal`**

![minimal mode](docs/img/mode-minimal.svg)

**`empty`**

![empty mode](docs/img/mode-empty.svg)

Prompts that belong to a part the mode hides are ignored (not even reported), so you can
switch modes without editing the rest.

### Bars of your own, and `Shift+Tab`

**`Shift+Tab` changes the bar** while brash runs, keeping what you have typed. Out of the box it
goes through `full`, `simple`, `minimal`, `empty` and round again. It lasts as long as that brash
runs: the file is not changed, and the next one starts with `mode` again.

![Shift+Tab goes through the four modes, and then through three bars of your own: work, system and focus](docs/img/bars.gif)

A **bar of your own** is a `[bar.NAME]` section with a `mode` and the `bar_*` prompts that differ.
This is the configuration of the second half of the animation (the icons need a
[Nerd Font](https://www.nerdfonts.com)):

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

#### What each bar shows

Every `bar_*` prompt of a bar is, in this order:

1. what its `[bar.NAME]` section says;
2. else what `[style]` says: put there what all your bars share;
3. else the [default of its mode](#defaults-of-the-rows).

An empty value (`bar_above_left = ""`) means "nothing here", and counts as saying something. The
mode decides which parts exist, so a prompt for a part the mode hides is not shown.

#### The sections

| In `[bar.NAME]` | |
|---|---|
| `mode` | `full`, `simple`, `minimal` or `empty`; `full` if it does not say |
| the `bar_*` prompts | any of them ([prompts and tokens](#6-prompts-and-tokens), [segments](#10-custom-segments) included) |

* Names are letters, numbers, `-` and `_`; capitals make no difference.
* `[bar.full]`, `[bar.simple]`, `[bar.minimal]` and `[bar.empty]` **change those modes**: their
  `mode` is their name.
* A bar changes only the mode and the `bar_*` prompts. The theme, `command_history`,
  `command_result` and the rest of `[style]` are the same for all.

```ini
[bar.full]                  # the full mode, with the host under the bar
bar_under_left = "\u@\h"
```

#### Which bars, and in what order

`mode` (in `[style]`) is the bar brash **starts** with: a mode or the name of one of yours.
`cycle` is what `Shift+Tab` goes through:

| `[style]` | `Shift+Tab` goes through |
|---|---|
| no `cycle` | `full`, `simple`, `minimal`, `empty`, then your bars in the order of the file |
| `cycle = "full, work, focus"` | those three, in that order |
| `cycle = "work, focus"` | those two, back and forth |

If brash starts with a bar that is not in the cycle, the first `Shift+Tab` goes to the first of
the cycle and that bar is not seen again: with `cycle = "work, focus"`, set `mode = "work"` too.

#### The key

With several completions shown, `Shift+Tab` goes back through them, as it always
did; otherwise it changes the bar. While a command runs the key is the program's.
`shift_tab_mode = 0` leaves the bar still.

A name in `mode` or `cycle` that is no bar, a key that a bar does not have or a wrong mode are
[reported at startup](#11-problems-in-the-configuration), with their line.

### Defaults of the rows

When you do not set a row, brash fills it according to the mode:

| Mode | `bar_above_left` | `bar_above_right` | `bar_under_left` | `bar_under_right` | other |
|---|---|---|---|---|---|
| `full` | `\h\_\w` | `\g` | `\u` | `cpu:\P mem:\F` | |
| `simple` | `\u@\h\_\w` | `\g cpu:\P mem:\F` | *(hidden)* | *(hidden)* | |
| `minimal` | `\h\_\w` | `\g cpu:\P mem:\F` | *(hidden)* | *(hidden)* | |
| `empty` | *(hidden)* | *(hidden)* | *(hidden)* | *(hidden)* | `bar_command = "\u@\h\_\w\$ "`, `bar_command_right = "\g cpu:\P mem:\F"` |

(`cpu` and `mem` need Linux; on macOS they are left out of the defaults.) What you write
always wins. `\g` shows the git branch, so it is empty outside a repository.

### The command line

* `bar_command` is the prompt before your text. If it has several lines (`\n`), everything
  but the last line is drawn just above the bar.
* `bar_command_right` is drawn flush right on the last row of what you type, in the room
  your text leaves; it is cut, never drawn over your text, and it is still there while a
  command runs.
* While a command runs, the bar shows your `bar_command`, a spinner and the command.

### Your own bar

```ini
[style]
bar_command      = "❯ "
bar_top_left     = "\u@\h"
bar_top_right    = "\A"
bar_bottom_left  = "\w"
bar_above_left   = ""
bar_above_right  = ""
bar_under_left   = "history \!"
bar_under_right  = "up \k"
```

![A custom bar](docs/img/custom-bar.svg)

### Blocks of color

`bar_shape` puts each part of what is around the bar in a block of its color, in the way of Powerline:

| Option in `[style]` | Default | Values |
|---|---|---|
| `bar_shape` | `none` | `arrow`, `round`, `slant`, `flame`, `fade`, `block`. The first four need a Nerd Font, or one with the Powerline signs |
| `bar_shape_fill` | `solid` | `solid`, the color; `soft`, a dark shade with the text in the color; `gradient`, from one color to another like the lines of the bar |
| `bar_shape_rows` | `around` | `around`, the rows above and under the bar; `lines`, what is on its lines; `all` |
| `bar_shape_gap` | `0` | `1` sets the blocks apart |

```ini
bar_shape = round
bar_shape_fill = soft
bar_shape_gap = 1
```

The colors are those of the theme. `brash-config` shows each one as you choose it.

### Icons

Prompts are text, so **icons are just characters**: paste them in any prompt. The pictures of
this guide use the icons of [Nerd Fonts](https://www.nerdfonts.com) (they need a Nerd Font in
your terminal, for example *JetBrainsMono Nerd Font*; without one they show as empty boxes):

```ini
bar_above_left  = " \u   \h   \w"        # user, host, folder (U+F007, U+F233, U+F07B)
bar_above_right = " \g \b \S \C \U"                 # git branch (U+E0A0)
bar_under_left  = " \A"                              # clock (U+F017)
bar_under_right = " \P   \F"                  # speedometer, chip (U+F0E4, U+F2DB)
```

Icons have no color of their own: they take the theme's `text` color, like any other literal
text. Find the code of an icon at [nerdfonts.com/cheat-sheet](https://www.nerdfonts.com/cheat-sheet).

On the top and bottom **lines**, a plain space is see-through (the line shows through the
text); use `\_` when you want a real, blank space.

### Bars to copy

Copy a block into `~/.config/brash/brash.conf` (replacing the sections with the same name) and start brash again. You need a [Nerd Font](https://www.nerdfonts.com) in your terminal; without one, here and in your terminal, the icons show as empty boxes.

#### Developer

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

#### System monitor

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

#### Everything on the lines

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

#### One line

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

#### Your own data

[Custom segments](#10-custom-segments) show the output of any command.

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

---

## 6. Prompts and tokens

Every prompt uses the syntax of bash's `PS1`: backslash tokens such as `\u` (user), `\h`
(host), `\w` (directory), `\t` (time), plus many that are brash's own (git, system,
last command...). `brash --list-prompt-tokens` prints the table below for your version.

```ini
bar_command = "\W (\g) \$ "     # → project (main) $
```

* `$NAME` and `${NAME}` insert an environment variable.
* `\n` starts a new line, `\\` is a backslash, `\101` is the character with octal code 101.
* `\[` and `\]` are accepted and ignored, so bash prompts work as they are.
* **Colors are not written in prompts.** Escape sequences (`\e[31m`, `\033[...m`) are
  ignored; each token takes its color from the theme, and the rest of the text from the
  theme's `text` color ([section 9](#9-themes-and-colors)).
* Unknown tokens, and `\x{name}` with no such segment, are reported when brash starts.
* `$(...)` and backticks are **not** run in prompts. For dynamic content use a
  [segment](#10-custom-segments).

### Token reference

**Information**

| Token | What it prints | Color key |
|---|---|---|
| `\u` | user name | `user` |
| `\h` | host name, up to the first dot | `host` |
| `\H` | full host name | `host_full` |
| `\w` | current directory ($HOME shown as ~); \w{2} keeps the last 2 components: …/dir/sub | `cwd` |
| `\W` | last component of the current directory | `dir` |
| `\g` | current git branch, empty outside a repository; colored by its state (clean, changed, staged...) | `git_clean/git_modified/git_staged/git_staged_modified` |
| `\i` | private IP address: the local address used to reach the internet, empty with no network | `ip` |
| `\I` | public IP address, asked in the background to api.ipify.org (or icanhazip.com, ifconfig.me) only when used, cached 10 minutes and asked again when the network changes (a VPN, another wifi); empty until it arrives or if offline | `ip_public` |
| `\$` | $ for a normal user, # for root (its own color, root) | `symbol` |
| `\s` | shell name (brash) | `shell` |
| `\v` | brash version | `version` |
| `\V` | brash version | `version_full` |
| `\j` | number of jobs (always 0) | `jobs` |
| `\l` | terminal device name | `tty` |
| `\!` | history number of this command | `history` |
| `\#` | command number | `number` |

**Date and time**

| Token | What it prints | Color key |
|---|---|---|
| `\t` | time, 24-hour HH:MM:SS | `time` |
| `\T` | time, 12-hour HH:MM:SS | `time_12` |
| `\@` | time, 12-hour am/pm | `time_ampm` |
| `\A` | time, 24-hour HH:MM | `time_short` |
| `\d` | date, "Tue May 26" | `date` |
| `\D{fmt}` | date with a strftime format, e.g. \D{%Y-%m-%d} | `date_format` |

**Last command**

| Token | What it prints | Color key |
|---|---|---|
| `\?` | exit code of the last command (0 when it worked); nothing before the first one | `exit_ok` |
| `\E` | "✗ 127": the exit code, only when the last command failed | `exit_fail` |
| `\K` | the result as a mark: ✓ when it worked, "✗ exit 127" when it failed; the default of command_result | `result_ok` |
| `\R` | how long the last command took: 50ms, 1.2s, 2m3s (in command_result: the command that just ended) | `duration` |

**Directory**

| Token | What it prints | Color key |
|---|---|---|
| `\p` | the directory with all but the last component cut to a letter: ~/r/brash | `path_short` |

**Git**

| Token | What it prints | Color key |
|---|---|---|
| `\b` | commits ahead and behind the upstream branch: ↑2↓1 (nothing if even or no upstream) | `ahead_behind` |
| `\S` | how many files are staged: +3 (nothing if none) | `staged_count` |
| `\C` | how many files are changed and not staged: ~2 | `changed_count` |
| `\U` | how many files are untracked: ?1 | `untracked_count` |
| `\Z` | how many stashes: ≡1 | `stash` |
| `\O` | the operation in progress: rebase 2/5, merge, cherry-pick, revert, bisect, am | `operation` |
| `\N` | the name of the repository (its top directory) | `repo` |
| `\f` | where you are inside the repository: src/ui (nothing at its root) | `repo_path` |
| `\L` | the nearest tag, like git describe: v1.2 or v1.2-3-g5c3d8e2 | `tag` |
| `\o` | the remote: github.com/user/repo | `remote` |

**System**

| Token | What it prints | Color key |
|---|---|---|
| `\k` | how long the machine has been on: 3d4h, 2h15m, 12m | `uptime` |
| `\F` | memory in use out of the total: 3.2G/15.5G (what the system could not give back, like free's "used") | `memory` |
| `\F{swap}` | the swap in use out of the total: 0.5G/4.0G (empty without swap) | `memory` |
| `\F{disk}` | the space in use out of the total in the filesystem of the current directory: 120G/500G | `memory` |
| `\F{tmux}` | the session and the window of tmux: `work:2` (empty outside tmux) | `shell` |
| `\F{agents}` | the [AI agents](#your-ai-agents) that wait for you, work and have ended: `1? 2⏳` | `changed_count`, `shell`, `staged_count` |
| `\F{ai}` | the context of the last conversation with an agent here, and the cost of today: `claude 84k · $2.10 today` | `shell` |
| `\F{windows}` | the [windows of tmux](#tmux), each with how it is: `1 brash · 2 make ⏳` (a click goes to one) | `shell` the current one, `jobs`, `exit_ok`, `exit_fail` by how it is, `path_short` the rest |
| `\F{vram}` | the same for the video card: 1.2G/8.0G (AMD, from sysfs; NVIDIA, asking `nvidia-smi` in the background every 5 s; empty without a card that tells it) | `memory` |
| `\Q` | how many processors the machine has: 8 | `cpus` |
| `\P` | how busy the processors are right now: 12% (empty for the first second, while it measures) | `cpu` |
| `\Y` | network traffic per second, received and sent, of the interface of the default route: ↓1.2M ↑30K (empty for the first second) | `net` |
| `\q` | the load average of the last minute: 0.42 | `load` |
| `\J` | how hot the machine is, from its hottest sensor: 54°C (empty without sensors) | `temp` |
| `\X{what}` | a graph of the last values, one a second: `▁▂▅▇`. `what` is `cpu`, `mem`, `load`, `temp`, `net`, `down`, `up`, or the name of a [segment](#10-custom-segments) that prints a number. 8 columns wide; `\X{cpu:20}` for 20 (60 at most) | `graph` |
| `\B` | the battery: 87%, or 87%+ while charging; nothing without one | `battery` |
| `\z` | ssh, inside an SSH session | `ssh` |
| `\y` | the active Python environment (virtualenv, venv or conda) | `pyenv` |

**Custom segments**

| Token | What it prints | Color key |
|---|---|---|
| `\x{name}` | the first line printed by the command called name in [segments]; run in the background, cached | `segment` |

**Characters**

| Token | What it prints | Color key |
|---|---|---|
| `\n` | newline |  |
| `\\` | a backslash |  |
| `\nnn` | character with octal code nnn, e.g. \101 is A |  |
| `\_` | a real space (on the bar's top/bottom lines a plain space is see-through) |  |
| `\[ \]` | ignored (accepted so bash prompts work unchanged) |  |

**Command line**

| Token | What it prints | Color key |
|---|---|---|
| `\c` | the command that was run; only means something in command_history and command_result | `command` |
| `\m` | the ◆ mark | `mark` |
| `\M` | the ❯ arrow | `arrow` |
| `\G` | the git branch with its parentheses and a space before, " (main)"; nothing outside a repository | `git_clean/git_modified/git_staged/git_staged_modified` |

**Variables**

| Token | What it prints | Color key |
|---|---|---|
| `$NAME ${NAME}` | value of an environment variable (in a banner file only ${NAME}) | `variable` |


Each token is painted with the theme key in its "Color key" column
([section 9](#9-themes-and-colors)).

![Git and system tokens](docs/img/tokens.svg)

Notes:

* `\g` is colored by the state of the repository: clean, changed, staged, or staged with more
  changes.
* `\I` (public IP) contacts `api.ipify.org` (or `icanhazip.com`, `ifconfig.me`) **only if
  some prompt or banner of yours contains it**, at most once every 10 minutes, in the
  background.
* `\P` is empty during the first second after starting, while it takes its first sample.
* `\k`, `\F`, `\Q`, `\P`, `\q`, `\J`, `\Y` and `\B` read `/proc` and `/sys`, so they work on Linux and WSL and
  print nothing on macOS.
* `\w{N}` keeps the last N components of the directory: `\w{2}` gives `…/dir/sub`.
* `\D{fmt}` takes a `strftime` format: `\D{%Y-%m-%d}`.

### Examples

```ini
# a two-line prompt: the first line goes above the bar
bar_command = "\u@\h \w\n❯ "

# git state in the row above the bar
bar_above_right = "[\g] \b \S \C \U \Z"          # [main] ↑1 +2 ~3 ?1 ≡1

# labels are plain text, so they take the theme's text color
bar_under_right = "ext:\I int:\i mem:\F cpus:\Q cpu:\P up:\k bat:\B"

# only show what exists: tokens that are empty print nothing, their labels stay
bar_above_right = "\g \O"                         # branch, and "rebase 2/5" while one runs
```

---

## 7. The lines around a command

Two lines frame the output of every command:

```
◆ ~/project (main) ❯ ls            ← command_history
Cargo.toml  README.md  src
  ✓  3ms                            ← command_result
```

![History and result](docs/img/history-format.svg)

Both are prompts, with the tokens above plus a few that only make sense here:

| Token | Meaning |
|---|---|
| `\c` | the command that was run |
| `\m` | the `◆` mark |
| `\M` | the `❯` arrow |
| `\G` | the git branch with parentheses and a leading space: ` (main)`; nothing outside a repository |
| `\K` | the result as a mark: `✓` when it worked, `✗ exit 127` when it failed |
| `\R` | how long it took: `50ms`, `1.2s`, `2m3s` |
| `\?` / `\E` | the exit code / `✗ 127` only when it failed |

In `command_result` they describe the command that **just ended**; anywhere else they
describe the previous one. `brash --list-history-tokens` prints this section.

```ini
command_history = "\m \w\G \M \c"          # the default
command_history = "\t \W\G \M \c"          # time, directory, branch, arrow, command
command_history = "[\!] \c"                # history number and command
command_history = "\m \u@\h \w\n  \M \c"   # two lines

command_result  = "  \K  \R"               # the default:  ✓  50ms    or    ✗ exit 1  1.2s
command_result  = "  \K"                   # only the mark
command_result  = "  \E \R"                # the time when it worked; "✗ 1 1.2s" when it failed
command_result  = "  \K in \R\n"           # ✓ in 50ms, then an empty line
```

---

## 8. The logo and the banner

At startup brash prints a logo (the built-in one, or your own file) with an entrance
animation, then the problems in your configuration if there are any.

![The logo](docs/img/banner.svg)

* `show_banner = 0` turns it off.
* `banner = "~/logo.txt"` uses a file instead. The file may contain **ANSI colors** (they are
  kept as they are) and **any prompt token** (`\u`, `\h`, `\w`, `\g`, `\t`, `\d`, `\s`, `\v`...),
  which are colored by the theme. Inside a banner file `$name`, `$(...)` and backticks are
  literal (ASCII art is full of `$`), `${NAME}` is a variable, and `\\` gives a backslash.
  Literal text with no color of its own takes the theme's `text` color.
* To make a colored banner with a tool such as `rban` or `figlet` and keep its colors,
  force them: such tools remove colors when their output is a pipe, so use their "always
  color" option (`rban --color --ansi-only DEV > banner.txt`), not a plain `|tee`.
* With `TERM=dumb`, `NO_COLOR` set, or when the output is not a terminal, the logo is printed
  without colors and without animation.

### Entrance animation

`logo_fx` chooses it, `logo_fx_ms` its duration (`brash --list-logo-fx` lists them):

| `logo_fx` | Effect | Also accepted |
|---|---|---|
| `none` | the logo appears at once | `off`, `no`, `0` |
| `scroll` | slides in from the left edge *(default)* | `scroll_left`, `slide`, `slide_left`, `left` |
| `scroll_right` | slides in from the right edge | `slide_right`, `right` |
| `reveal` | uncovered from left to right | `wipe` |
| `lines` | one row after another, from the top | `line`, `rows` |
| `type` | typed out character by character | `typewriter`, `typing` |

Any key press or a resize skips the animation. If the logo does not fit the screen, or the
terminal has no colors, it is printed at once.

### When the configuration has errors

The logo turns **red** and **shakes** three times, and the problems are listed under it,
each with its line:

![Errors in the configuration](docs/img/config-error.svg)

---

## 9. Themes and colors

A **theme** gives a color to every part of brash: the lines of the bar, the diamond, `✓` and
`✗`, the git states, and **each token** of the prompts. There are 43 built in:

`default` · `terminal` · `monokai` · `monokai-pro` · `dracula` · `nord` · `solarized-dark` ·
`solarized-light` · `gruvbox-dark` · `gruvbox-light` · `tokyo-night` · `one-dark` · `one-light` ·
`catppuccin-mocha` · `catppuccin-macchiato` · `catppuccin-frappe` · `catppuccin-latte` ·
`github-dark` · `github-light` · `material-palenight` · `material-ocean` · `ayu-dark` ·
`ayu-mirage` · `ayu-light` · `night-owl` · `synthwave-84` · `tomorrow-night` · `zenburn` ·
`rose-pine` · `rose-pine-dawn` · `kanagawa` · `everforest` · `oceanic-next` · `vscode-dark` ·
`darcula`

```ini
[style]
theme = "dracula"
```

![dracula](docs/img/theme-dracula.svg)

![nord](docs/img/theme-nord.svg)

![solarized-light](docs/img/theme-solarized-light.svg)

* **`default`**: a night-blue palette with nearby magentas; its text is bright white.
* **`terminal`**: no fixed colors, only the 16 ANSI colors of your terminal, so it follows
  your terminal's own theme (and the built-in logo keeps its own colors).
* Names are forgiving: `Tokyo Night`, `tokyo_night` and `tokyo-night` are the same.
* Every theme has a text color that suits it: light on the dark ones, dark on the light ones.

See what a theme looks like, painted with its own colors:

```sh
brash --list-themes
brash --preview-theme nord
brash --preview-theme all
```

![preview](docs/img/preview-theme.svg)

### Choosing one, and base16 schemes

`brash --themes` lists them all and shows each on your own bar as you move: `↑` / `↓` to go
through, write to filter, `Enter` writes `theme = "..."` in your `brash.conf` (as `brash-themes`,
the brash it ran in takes it at once), `Esc` leaves things as they were.

`brash --import-base16 FILE [NAME]` makes a theme of a
[base16](https://github.com/tinted-theming/schemes) scheme (a `.yaml` file you download), and
saves it in `~/.config/brash/themes/`.

### Truecolor and 256 colors

With `COLORTERM=truecolor` (or `24bit`) brash uses exact RGB colors. Otherwise it falls back
to the nearest of the 256-color palette.

### Your own theme: a `.theme` file

Save a file `NAME.theme` in `~/.config/brash/` (or in `~/.config/brash/themes/`) and select
it with `theme = "NAME"` (a path also works: `theme = "~/mytheme.theme"`). The quickest
way to start is to dump an existing theme:

```sh
brash --dump-theme dracula > ~/.config/brash/mine.theme
```

A `.theme` file has the sections `[colors]`, `[git]` and `[prompt]`, one `key = color` per
line, and an optional `base = "name"` that starts from another theme so you only write what
changes:

```ini
base = "nord"

[colors]
accent = "#ff8800"

[prompt]
user  = "bright-green"
input = "#ffffff"
```

A color is:

* `"#rrggbb"` or `"#rgb"`;
* a palette number, `"0"` to `"255"`;
* an ANSI name: `black red green yellow blue magenta cyan gray dark-gray bright-red
  bright-green bright-yellow bright-blue bright-magenta bright-cyan bright-white`.

Some keys **follow** another one until you give them their own color (`host_full` follows
`host`, `staged_count` follows `staged`...). Setting such a key to `"none"` (or `"inherit"`)
makes it follow again. `text`, `command`, `variable`, `segment` and `result_time` use the
terminal's color (or dim) with `"none"`.

### Colors in `brash.conf` itself

You do not need a file to change a color or two: the same sections and keys work inside
`brash.conf`, and **what you write there wins over the theme**:

```ini
[style]
theme = "dracula"

[colors]
accent = "#ff8800"        # the diamond and the arrow

[git]
clean = "bright-green"

[prompt]
text  = "#ffffff"         # literal text of the prompts
input = "bright-cyan"     # what you type
```

A color in the wrong section, an unknown key or an invalid value is reported with its line.

### Commands run with `sudo`

A command that starts with `sudo` stands out: as soon as you type `sudo ` the whole line is
painted **bright white on a red background**, and the same colors are used for the command in the
line printed when it runs (`command_history`, the `\c` token). It is the same in every theme.
Only the word `sudo` at the start counts: `sudoedit x` and `echo sudo ls` are not painted.

Two keys of the `[prompt]` section change it, in a theme file or in `brash.conf`:

```ini
[prompt]
sudo    = "#ffffff"        # the text
sudo_bg = "#b00020"        # the background
```

* `sudo_bg = "none"` leaves the background alone, so only the text color changes;
* `sudo = "none"` keeps the usual text color (the `input` / `command` one) and only paints the background;
* with both set to `"none"` a `sudo` command looks like any other.

### Key reference

The values shown are those of the `default` theme.

#### `[colors]`

| Key | Default theme | What it colors |
|---|---|---|
| `accent` | `#7aa2f7` | the diamond and the arrow before each command, the selected completion |
| `path` | `#89ddff` | the working directory (the other path colors follow it) |
| `branch` | `#bb9af7` | the git branch while its state is not known yet (see [git] below) |
| `success` | `#5ccfe6` | the check mark after a command that worked |
| `error` | `#f06bd9` | "exit N" after a failed command |
| `warn` | `#c792ea` | the spinner while a command runs |
| `line` | `#6a8ad1` | the horizontal lines of the command bar |
| `logo` | `#7aa2f7` | base color of the built-in logo (its edges and highlights are shades of it) |

#### `[git]`

| Key | Default theme | What it colors |
|---|---|---|
| `clean` | `#5ccfe6` | branch color when the working tree is 100% clean |
| `modified` | `#c792ea` | branch color with changed files that are not staged (new untracked files count too) |
| `staged` | `#7aa2f7` | branch color with staged files, not committed, and nothing else changed |
| `staged_modified` | `#f06bd9` | branch color with staged files AND more changes not staged |
| `ahead_behind` | `#bb9af7` | \b  commits ahead and behind the upstream, `↑2↓1` (follows branch) |
| `staged_count` | `#7aa2f7` | \S  how many files are staged, `+3` (follows staged) |
| `changed_count` | `#c792ea` | \C  how many files are changed and not staged, `~2` (follows modified) |
| `untracked_count` | `#c792ea` | \U  how many files are untracked, `?1` (follows modified) |
| `stash` | `#bb9af7` | \Z  how many stashes, `≡1` (follows branch) |
| `operation` | `#f06bd9` | \O  the operation in progress: rebase 2/5, merge... (follows error) |
| `repo` | `#89ddff` | \N  the name of the repository (follows path) |
| `repo_path` | `#4ea8e9` | \f  where you are inside the repository (follows dir) |
| `tag` | `#bb9af7` | \L  the nearest tag, `v1.2-3-g5c3d8e2` (follows branch) |
| `remote` | `#4ea8e9` | \o  the remote, `github.com/user/repo` (follows dir) |

#### `[prompt]`

| Key | Default theme | What it colors |
|---|---|---|
| `user` | `#5ccfe6` | \u  the user name |
| `host` | `#7aa2f7` | \h \H  the host name |
| `cwd` | `#89ddff` | \w  the current directory, whole path |
| `dir` | `#4ea8e9` | \W  the current directory, last component |
| `symbol` | `#a2aef4` | \$  the $ of a normal user |
| `root` | `#f06bd9` | \$  the # when you are root |
| `shell` | `#c6bbf7` | \s  the shell name |
| `version` | `#ab91f1` | \v \V  the brash version |
| `jobs` | `#8f9af1` | \j  the number of jobs |
| `tty` | `#e6aff5` | \l  the terminal name |
| `number` | `#f08ef1` | \! \#  the history / command number |
| `time` | `#c792ea` | \t \T \@ \A  the time |
| `date` | `#dc7bef` | \d \D{fmt}  the date |
| `ip` | `#f293cf` | \i  the private IP address |
| `ip_public` | `#f5adda` | \I  the public IP address |
| `host_full` | `#7aa2f7` | \H  the full host name (follows host) |
| `version_full` | `#ab91f1` | \V  the brash version (follows version) |
| `history` | `#f08ef1` | \!  the history number (follows number) |
| `time_12` | `#c792ea` | \T  the 12-hour time (follows time) |
| `time_ampm` | `#c792ea` | \@  the 12-hour time with am/pm (follows time) |
| `time_short` | `#c792ea` | \A  the 24-hour time without seconds (follows time) |
| `date_format` | `#dc7bef` | \D{fmt}  a date with your own format (follows date) |
| `variable` | `none` | $NAME ${NAME}  the value of an environment variable ("none": terminal color) |
| `text` | `#ffffff` | the text of a prompt (and of the logo) that is not a token: labels, brackets, spaces ("none": terminal color) |
| `input` | `#ffffff` | the command you type in the bar (follows text) |
| `preview` | `#6a8ad1` | the faint rest of the command that Tab would complete, unless `command_preview = 0` (follows line) |
| `sudo` | `bright-white` | the text of a command that starts with `sudo`, as you type it and in the line printed when it runs ("none": the usual color) |
| `sudo_bg` | `red` | the background of a command that starts with `sudo`, same places ("none": no background) |
| `command` | `none` | \c  the command in the line printed when it runs ("none": dim) |
| `mark` | `#7aa2f7` | \m  the ◆ mark (follows accent) |
| `arrow` | `#7aa2f7` | \M  the ❯ arrow (follows accent) |
| `memory` | `#e6aff5` | \F  memory in use out of the total, `3.2G/15.5G` (follows tty) |
| `cpus` | `#ab91f1` | \Q  how many processors the machine has (follows uptime) |
| `cpu` | `#c792ea` | \P  how busy the processors are, `12%` (follows warn) |
| `graph` | `none` | \X  the small graphs, `▁▂▅▇` (follows cpu) |
| `result_ok` | `#5ccfe6` | \K  the check mark ✓ in the line printed when a command ends (follows success) |
| `result_fail` | `#f06bd9` | \K  the "✗ exit N" of a command that failed, in that line (follows error) |
| `result_time` | `none` | \R  how long the command took, in that line ("none": dim) |
| `exit_ok` | `#5ccfe6` | \?  the exit code of the last command when it worked (follows success) |
| `exit_fail` | `#f06bd9` | \?  and \E  the exit code when it failed (follows error) |
| `duration` | `#c792ea` | \R  how long the last command took (follows warn) |
| `path_short` | `#89ddff` | \p  the directory abbreviated, `~/r/brash` (follows cwd) |
| `pyenv` | `#c6bbf7` | \y  the active Python environment (follows shell) |
| `ssh` | `#c792ea` | \z  `ssh` inside an SSH session (follows warn) |
| `battery` | `#5ccfe6` | \B  the battery, `87%` (follows success) |
| `battery_low` | `#f06bd9` | \B  the battery when it is low and not charging (follows error) |
| `uptime` | `#ab91f1` | \k  how long the machine has been on, `3d4h` (follows version) |
| `segment` | `none` | \x{name}  the output of a [segments] command ("none": terminal color) |

How the main ones relate: `text` colors the text of prompts that is not a token (labels,
brackets, spaces) and the literal text of the logo; `input` is what you type in the bar and
follows `text` until you set it; `command`, `mark` and `arrow` color the line printed when a
command runs (`mark` and `arrow` follow `accent`); `result_ok`/`result_fail`/`result_time`
color the result line.

---

## 10. Custom segments

A **segment** is a shell command whose output you can show anywhere in a prompt with
`\x{name}`:

```ini
[segments]
ttl  = 30                                      # seconds a result is reused (default 30)
copy = "kube load"                             # the segments a click copies (default: none)
kube = "kubectl config current-context"
node = "node --version"
load = "cut -d' ' -f1 /proc/loadavg"

[style]
bar_under_left  = "k8s:\x{kube}"
bar_under_right = "node \x{node}  load \x{load}"
```

A segment **never makes the prompt wait**:

* it runs in the background, with a limit of 3 seconds (then it is killed with all its
  children);
* the prompt shows its last result (nothing until the first one arrives);
* it runs again when the result is older than `ttl` or when you change directory;
* only the first line of the output is used, cleaned of control characters and cut to 60
  characters; a command that fails or prints nothing shows nothing;
* the command runs with your configured shell and in the current directory.

Clicking a segment copies nothing unless it is in `copy` (names separated by spaces or commas):
`copy = "kube load"` makes a click on those two copy their output (the clicks need `fixed_bar`,
see [section 3](#3-using-brash)). `copy` is checked: a name that is not a segment is reported.
`ttl` and `copy` are not segment names.

A segment name may use letters, digits, `_` and `-`. Its color is the theme key `segment`.
A banner that uses `\x{...}` waits up to 1.5 s for the first results.

---

## 11. Problems in the configuration

brash checks the whole file when it starts and tells you **everything** that is wrong, each
with its line, in the theme's warning color under the logo:

* unknown sections and keys, and keys in the wrong section (`theme` in `[system]`);
* lines that are not `key = value`, or text outside any section;
* values that make no sense (`show_banner = maybe`, `logo_fx_ms = fast`, `mode = tiny`);
* unknown tokens in a prompt, and `\x{name}` with no such segment;
* unknown themes and unreadable files (the banner, a `.theme`), invalid colors;
* a `shell` that does not exist or cannot run.

brash always starts, falling back to the default for each wrong value. To make sure
the warnings are seen, the logo turns red and shakes (see [section 8](#8-the-logo-and-the-banner)).

---

## 12. Command-line options

```
brash [OPTION]
brash -c COMMAND [NAME [ARG...]]
brash [SHELL-OPTION...] SCRIPT [ARG...]
```

Without options brash starts the bar. With `-c`, a script, any option that is not in the table
(`-s`, `-e`, `--norc`...), or without a terminal on standard input or output, it runs the shell it
wraps with the same arguments (see *Is brash a shell?* above).

| Option | What it does |
|---|---|
| `-i` | interactive: the default on a terminal, accepted for compatibility |
| `-l`, `--login` | a login shell: take the environment of a login session of the wrapped shell first |
| `--list-themes` | list the built-in themes and your `.theme` files |
| `--preview-theme NAME` | show what theme `NAME` looks like; `all` shows every theme |
| `--dump-theme NAME` | print a complete `.theme` file with the colors of `NAME` |
| `--themes` | [choose a theme](#choosing-one-and-base16-schemes), seeing each one on your bar |
| `--import-base16 FILE [NAME]` | make a theme of a base16 scheme |
| `--list-prompt-tokens` | the tokens for prompts, and the color key of each |
| `--list-history-tokens` | the tokens for `command_history` and `command_result` (also `--list-result-tokens`) |
| `--list-logo-fx` | the entrance animations for the logo |
| `--dump-config` | the default `brash.conf`, all commented out |
| `--autostart [SHELL...]` | add to the shells' startup files the lines that start brash: asks for each shell found, or adds it to the ones you name ([details](#start-brash-automatically-and-leave-with-it)) |
| `--no-autostart` | take those lines out of every startup file |
| `--update` | look for a new version ([Update](#update)) |
| `-V`, `--version` | the version |
| `-h`, `--help` | the help |

---

## 13. Files, variables and platforms

| Path | What |
|---|---|
| `~/.config/brash/brash.conf` | the configuration (`$XDG_CONFIG_HOME/brash/brash.conf` if that variable is set) |
| `~/.config/brash/*.theme`, `~/.config/brash/themes/*.theme` | your themes |
| `~/.config/brash/recipes` | your [recipes](#recipes) |
| `~/.brash_history` | the command history |
| `~/.local/bin/brash` | the binary, when installed with `install.sh` |

Variable brash sets: `BRASH=1`, for itself and everything it starts.

Variables brash reads: `SHELL` (default shell), `XDG_CONFIG_HOME`, `HOME`, `COLORTERM`
(`truecolor`/`24bit` for exact colors), `TERM`, `NO_COLOR`. For the installer: `BRASH_VERSION`,
`BRASH_INSTALL_DIR`, `BRASH_BASE_URL`, `BRASH_REPO`.

**Platforms**

| System | Notes |
|---|---|
| Linux (x86-64, ARM64) | fully supported; the binary is static (musl) and needs no libraries |
| WSL | same as Linux |
| macOS (Intel, Apple Silicon) | supported; the system tokens `\k \F \Q \P \B` print nothing yet, and the default rows leave out `cpu:`/`mem:` |

---

## 14. Troubleshooting

**The right side of the command line flickers (ssh + tmux).** brash draws each frame as one
*synchronized update*. If your terminal or an old tmux ignores that, flicker can still
happen; try a terminal and tmux that support it (tmux 3.4+; Alacritty 0.13+, kitty,
WezTerm, foot, iTerm2, Windows Terminal) and, for a clock, `\A` instead of `\t` so it changes
once a minute.

**`tee`/Emacs lose the colors of a banner I made.** Many tools drop colors when the output is
not a terminal; ask them to force it (`rban --color`). Emacs' ANSI modes (`ansi-color-apply`)
turn the escape codes into display properties and delete them from the text, so saving the
buffer stores plain text; generate the file outside Emacs.

**With `fixed_bar` I cannot select text with the mouse.** brash has the mouse so that the
wheel scrolls the output. In kitty, WezTerm, Alacritty, foot, Ghostty and Windows Terminal it
selects and copies by itself; in the others hold `Shift` (or `Alt`, in some terminals) while you
drag, or set `selection = 1` if yours takes OSC 52 copies. If you never want any of that, set
`fixed_bar = 0` in `[system]`.

**brash says `Copied` but nothing is in the clipboard.** The terminal ignored the copy (OSC 52).
iTerm2: Settings > General > Selection > "Applications in terminal may access clipboard"; tmux:
`set -g set-clipboard on`; xterm: `allowWindowOps`. Otherwise use `selection = 0` and `Shift`+drag.

**My aliases do not work.** brash reads them from the shell in `[system] shell`
(`shell -i -c alias`). Check that `shell` is the shell where they are defined.

**A program draws wrongly or the bar does not come back.** Report it with the command: it is
probably a full-screen program missing from the recognized list. brash handles the
alternate screen automatically, but a program that never leaves it can confuse the bar.

**`\I` (public IP) is empty.** It is looked up in the background the first time; it stays
empty if you are offline or the lookup services are blocked.

**Everything is red at startup.** There are problems in your `brash.conf`; they are listed
under the logo. Fix those lines, or start from a fresh `brash --dump-config`.

---

## 15. Building, releases and contributing

### From source

You need Rust 1.88 or newer ([rustup.rs](https://rustup.rs)); CI builds with exactly 1.88 to keep that true.

```sh
git clone https://github.com/qtx-es/brash
cd brash
cargo build --release          # target/release/brash
cargo test                     # the unit tests
```

A fully static Linux binary:

```sh
rustup target add x86_64-unknown-linux-musl
cargo build --release --target x86_64-unknown-linux-musl
```

### Releases

Releases are made by GitHub Actions ([`release.yml`](.github/workflows/release.yml)). To
publish version `0.2.0`:

1. add a `## 0.2.0` section at the top of [`CHANGELOG.md`](CHANGELOG.md) (it is what `brash-update`
   prints for those who are updating: keep the headings as version numbers) and set
   `version = "0.2.0"` in `Cargo.toml`, and commit them;
2. `git tag v0.2.0 && git push origin v0.2.0`.

The workflow checks that the tag matches `Cargo.toml`, builds and tests static binaries for
`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`, `x86_64-apple-darwin` and
`aarch64-apple-darwin`, and publishes a GitHub release with, for each of them,
`brash-<target>.tar.gz` and its `.sha256`, plus `install.sh`, `uninstall.sh` and `brash.conf`.
For Linux it also makes a `.deb` and a pacman package ([`scripts/package.sh`](scripts/package.sh)).
The workflow builds with `BRASH_SELF_UPDATE=1`: only those binaries update themselves.

crates.io is published by hand, once the tag is pushed: `cargo publish` (it needs `cargo login`
once). A published version can be yanked, never replaced.


`install.sh` always installs the latest release.

[`ci.yml`](.github/workflows/ci.yml) builds, tests and runs `clippy` on Linux and macOS for
every push and pull request.

### The images of this guide

They are generated from the real program by `scripts/screenshots.py`: it runs brash in a
pseudo-terminal, reads the screen and draws it as SVG, with the text set in **JetBrains Mono**
and the icons of the **Nerd Fonts** *Symbols Only* font. The characters are drawn as vector
outlines, so the pictures look the same everywhere and need no font in the viewer.

```sh
pip install pyte fonttools
cargo build --release
python3 scripts/screenshots.py
```

The two fonts (both under the [SIL Open Font License](https://openfontlicense.org)) are
downloaded the first time, into `scripts/fonts/`, which is not committed.

The animations (`docs/img/*.gif`) are made the same way by `scripts/demo.py`, which types and
moves the mouse in a real brash (it needs `pip install pillow`, `rsvg-convert`, bash, git and nano,
and the fonts that `screenshots.py` downloads):

```sh
python3 scripts/demo.py                     # all of them
python3 scripts/demo.py target/release/brash blocks output   # some of them
```

### Layout of the code

| File | What |
|---|---|
| `src/main.rs` | startup, the main loop, scrollback, resize, command-line options |
| `src/app.rs`, `src/keys.rs` | state, line editing and key bindings |
| `src/ui.rs` | drawing the bar |
| `src/prompt.rs` | prompt syntax and tokens |
| `src/theme.rs` | themes, `.theme` files, colors |
| `src/config.rs` | `brash.conf` |
| `src/executor.rs`, `src/builtins.rs` | running commands, interactive programs, built-ins |
| `src/banner.rs`, `src/fx.rs` | the logo and its animations |
| `src/tmux.rs` | tmux: the name of the window, what each pane says of itself, the windows on the bar, the list of panes |
| `src/beside.rs`, `src/grab.rs` | a line run in another pane; the output of another pane |
| `src/magit.rs`, `src/magit/`, `src/gitrepo.rs` | `brash-git`: its keys, menus and screen; what it knows of a repository; pull requests, blame |
| `src/ai.rs`, `src/ai/`, `src/assist.rs` | the AI agents: how they are asked, which are open, what they changed, their conversations; and what brash does with it |
| `src/board.rs`, `src/repos.rs` | a list that keeps itself up to date; that of the repositories |
| `src/extras.rs`, `src/live.rs` | the options of what follows, and how the bar uses it |
| `src/rehearse.rs`, `src/pipes.rs`, `src/knobs.rs`, `src/origin.rs` | trying a command apart, pipes while they are written, numbers as sliders, which command made a file |
| `src/build.rs` | the colors of what compilers, make and cmake print |
| `src/again.rs`, `src/heat.rs`, `src/mood.rs`, `src/photo.rs` | what is not as the last time, the heat of the numbers, the mood of the bar, themes from a photo |
| `src/stage.rs`, `src/river.rs`, `src/sky.rs`, `src/script.rs` | screens of brash's own: the river, the sky, the script |
| `src/impact.rs`, `src/calc.rs`, `src/ports.rs`, `src/picture.rs`, `src/shapes.rs` | what a command would touch, sums, ports, pictures, blocks of color |
| `src/peek.rs`, `src/peek/` | what is in each kind of file, and its own screen |
| `src/fish.rs` | the fish that stays to be asked by `Tab` |
| `src/ready.rs` | the shell that waits for the next command, without the persistent shell |
| `src/session.rs` | the persistent shell |
| `src/highlight.rs`, `src/suggest.rs`, `src/jump.rs` | colors as you type, what you meant, `z` |
| `src/actions.rs`, `src/palette.rs`, `src/recipes.rs` | brash's commands on what ran, the palette, recipes |
| `src/frame.rs`, `src/safe_backend.rs` | the frame around the terminal, and drawing inside it |
| `src/notes.rs` | the notes about commands |
| `src/diff.rs`, `src/share.rs`, `src/watch.rs` | comparing, pictures and Markdown, watching files |
| `src/multiline.rs`, `src/editor.rs`, `src/table.rs` | commands of several lines, the editor, tables |
| `src/settings.rs` | `brash-config`: the settings, their examples, and writing them in `brash.conf` |
| `src/tour.rs`, `src/tour_pages.rs` | `brash-tour`: the menu and the tours, and what they say |
| `src/blocks.rs` | command blocks: which lines are of which command, folding |
| `src/panel.rs`, `src/recall.rs` | the floating panel, and the history panel's search |
| `src/git.rs`, `src/sysinfo.rs`, `src/net.rs`, `src/segments.rs` | data for tokens |

## A project's own aliases: `.brash`

A file called `.brash` in a directory (or above the one you are in) can say `alias deploy='./scripts/deploy.sh staging'`
and `segment env = cat .env-name`. brash offers it when you enter and loads it only after `brash-trust yes`;
`brash-trust` shows what it says first. It never runs anything by itself, and if the file changes it asks again.

## Prod in red

A segment whose output holds `prod`, `production` or `live` (`danger` in `[segments]` changes the words) is shown
in red, and a command that changes something (`kubectl delete`, `terraform apply`, `rm -rf`, `docker system prune`...)
needs `Enter` twice while it is there (`danger_confirm = 0` turns that off).

## Right click, previews and the rest

A right click on a path, a web address, an IP or a commit hash in the output shows what can be done with it.
`Tab` lists show a few lines of the one chosen (the log of a branch, a container or a pod). `Ctrl+O` in the
search (`Alt+/`) turns it into `brash-grep`, which lists only the matching lines of the session, command by
command. `brash-stats` tells how you use the shell; `brash-doctor` what your terminal does, and how long your shell, `git`, `Tab`
and each segment of the bar took the last time (the slowest first, with what to do if it is slow).

## A frame around the terminal

`frame = full` in `[style]` puts a frame around the whole terminal, and `frame = lines` only a line above and another below, that take
no columns. It is off by default. It has the lines of `border` and the colors of `gradient`, the lines of the bar join its sides, and it says things:

* **How far a command is** (`frame_progress`): it fills up, with the clock, with the percentage that the command prints.
* **How things are** (`frame_state`): it turns red for a moment when a command fails; it is always red if you are root, and in the
  warning color over `ssh`. With `bar_mood` it leans with the lines of the bar.
* **What you write on it**: `frame_top_left`, `frame_top_center`, `frame_top_right`, `frame_bottom_left`, `frame_bottom_center` and
  `frame_bottom_right`, with [the same tokens](#token-reference) as the bar.

```
[style]
frame = full
border = rounded
frame_top_left = "\w"
frame_bottom_right = "\t"
```

It needs `fixed_bar = 1`, since brash is then who keeps what scrolls: with a frame, the terminal's own scrollback does not get it (the wheel
goes through the output as always). A program that takes the screen (`vim`, `ssh`, a REPL) has all of it, and the frame is back when it ends.
With `full`, what you select with the mouse and `Shift` over several lines has the sides of the frame in it, as it is the terminal who
selects: copy the output with `c` on its block or `brash-copy`, or use `frame = lines`, that has no sides.
There is none in a terminal narrower than `frame_below` columns (80) or with fewer than 12 rows. Inside tmux each pane with
brash has its own; as the panes have borders already, `frame_tmux = 0` leaves them without it.

## Looks: borders, gradient, stripes, icons

`border` (`rounded`, `double`, `thick`), `gradient`, `block_bar`, `block_time`, `result_right`, `zebra`, `icons`,
`log_colors` and `fade` in `[style]` change how things look; with `result_right = 1` how a command went (`✓  3ms`) is written at the right end of
the line of the command, joined to it by a line, instead of in a line of its own below the output (when that line has already gone off the screen it goes below the output, with the line before it);
`gradient` is `"theme"` by default: the lines of the bar go from the accent of the theme to its path color, so each theme has its own
(`gradient = "off"` leaves them plain, and `gradient = "#ff5f87, #5f87ff"` takes two colors of your own); `brash.conf` has each of them with its default.
Scrolled back in a long output, a mark at the right edge shows each error and warning, and a click goes to it.
`breathe`, `run_timer`, `syntax_colors`, `indent_guides` and `block_gap` do the rest: the bar's lines glow and count the time
while a command runs, diffs and JSON keys have color, the indentation of the output has faint guides (only drawn: a copy
does not have them), and a fine line goes before each command. `brash-themes from "#5f87ff" blue` makes a theme of one color, and
`brash-themes from photo.jpg [name]` one of the colors of a photo: they are made light or dark enough to be read over your background, and success, error and warning keep their
meaning. You see it at once in this session; `brash-themes` is where it is chosen to stay.
`brash-session save work` keeps the directory, the variables you exported and the last 20 commands; `brash-session
open work` brings them back.
