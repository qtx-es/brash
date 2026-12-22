//! What the tour says: the introduction, and a short tour for each thing brash does.

use crate::tour::{Page, Step::*, Topic};

pub const INTRO: &[Page] = &[
    Page {
        title: "Welcome",
        text: "brash keeps a bar at the bottom where you write, and your own shell runs what you write. Here is what it adds. Nothing in this tour runs anything.",
        keys: &[("→ space", "next page"), ("←", "back"), ("Enter", "take the example to your line"), ("q", "leave")],
        demo: &[Pause(300), Type("echo hello"), Pause(300), Run, Out(" hello"), Out("+ ✓  3ms")],
        example: "",
    },
    Page {
        title: "It helps while you type",
        text: "Commands are colored as you write them, a command that does not exist shows in red, and Tab completes names, options and subcommands.",
        keys: &[("Tab", "complete, with a list"), ("→", "take the suggestion"), ("Alt+P", "everything brash can do")],
        demo: &[Type("gti status"), Pause(500), Run, Out("! gti: command not found"), Out("! ✗ exit 127"), Out("~ did you mean: git status   → takes it"), Pause(600), Key("→"), Type("git status"), Pause(300), Run, Out(" On branch main"), Out("+ ✓  8ms")],
        example: "git status",
    },
    Page {
        title: "Commands of several lines",
        text: "An unfinished command goes on to the next line instead of failing. Move around it with the arrows, or open it in your editor.",
        keys: &[("Alt+Enter", "a new line anywhere"), ("Ctrl+X Ctrl+E", "edit in your editor")],
        demo: &[Type("for f in *.rs; do"), Key("Enter"), Type("\n  wc -l \"$f\""), Key("Enter"), Type("\ndone"), Pause(300), Run, Out("  210 main.rs"), Out("   64 lib.rs"), Out("+ ✓  6ms")],
        example: "for f in *; do\n  echo \"$f\"\ndone",
    },
    Page {
        title: "Every command is a block",
        text: "Go back through what ran: copy the output, edit the command again, fold it, or search all of it.",
        keys: &[("Ctrl+↑", "choose a block"), ("c  y  m", "copy output, command, Markdown"), ("space", "fold"), ("Alt+/", "search the output"), ("Ctrl+R", "search the history")],
        demo: &[Type("make test"), Run, Out(" running 12 tests"), Out(" test result: ok. 12 passed"), Out("+ ✓  2.1s"), Pause(500), Key("Ctrl+↑"), Out("* ▎block 1/1 ✓ make test"), Pause(500), Key("c"), Out("~ copied the output")],
        example: "",
    },
    Page {
        title: "Use what the output says",
        text: "Pick a path, a hash or a number out of what was printed, or see columns as a table you can sort and filter.",
        keys: &[("Alt+O", "take a word of the output"), ("t on a block", "see it as a table"), ("brash-table", "the last output, or a file")],
        demo: &[Type("git log --oneline -2"), Run, Out(" f929aac Version 0.1.18"), Out(" 5843ece Version 0.1.17"), Pause(400), Type("git show "), Key("Alt+O"), Out("* ▸ f929aac"), Pause(500), Key("Enter"), Type("f929aac")],
        example: "df -h",
    },
    Page {
        title: "Compare, share, watch",
        text: "See what changed since the last run, save a command and its output as a picture, or run it again every time your files change.",
        keys: &[("brash-diff", "against the run before"), ("brash-share", "SVG, or md for Markdown"), ("brash-watch", "again when files change")],
        demo: &[Type("ls"), Run, Out(" a.txt  b.txt  new.txt"), Out("+ ✓  4ms"), Type("brash-diff"), Run, Out("! - a.txt  b.txt"), Out("+ + a.txt  b.txt  new.txt")],
        example: "brash-share",
    },
    Page {
        title: "Recipes and shortcuts",
        text: "Keep the commands you always have to look up, with holes to fill. And jump to a directory by a piece of its name.",
        keys: &[("recipe add NAME …", "keep one, with {{holes}}"), ("Tab", "go to the next hole"), ("z words", "jump to a directory")],
        demo: &[Type("recipe add find find . -name '{{what}}'"), Run, Out("~ kept: find"), Type("find . -name '‹what›'"), Pause(700), Key("Tab"), Pause(300), Run, Out(" ./notes.md"), Type("z proj"), Run, Out("~ ~/code/projects")],
        example: "recipe add find find . -name '{{what}}'",
    },
    Page {
        title: "Go on from an output",
        text: "Filter what was printed without running it again, jump through the errors, open JSON as a tree, keep an output in sight, or save the session.",
        keys: &[("| command", "on the last output"), ("Alt+E", "open the next error"), ("brash-json", "JSON as a tree"), ("brash-pin", "keep it above the bar"), ("brash-save x.sh", "also .md and .cast")],
        demo: &[Type("make"), Run, Out(" warning: unused variable"), Out("! main.c:12:5: error: expected ';'"), Out("! ✗ exit 2"), Pause(400), Type("| grep error"), Run, Out(" main.c:12:5: error: expected ';'"), Pause(500), Key("Alt+E"), Out("~ your editor opens main.c at line 12")],
        example: "brash-save session.md",
    },
    Page {
        title: "Less to remember",
        text: "Ask what the options do, pick a branch or a process from a list, leave the next command waiting, and compare two outputs.",
        keys: &[("Alt+H", "what the options do"), ("Tab", "choose a branch, a process…"), ("Alt+Q", "queue while one runs"), ("v twice", "two blocks side by side"), ("Ctrl+click", "decode a timestamp or JWT")],
        demo: &[Type("tar -xzf"), Key("Alt+H"), Out("* -x  extract files from an archive"), Out("* -z  filter the archive through gzip"), Out("* -f  use archive file"), Pause(900), Type("git switch "), Key("Tab"), Out("* ▸ feature/login   2 days ago · add the form"), Out("   fix/typo        a week ago · readme")],
        example: "git switch ",
    },
    Page {
        title: "At hand",
        text: "Go back to the directory before with a key, put an environment variable on the line, run a command again every few seconds, and let a long one tell you when it ends.",
        keys: &[("Alt+←  Alt+→", "back / forward in directories"), ("Alt+V", "an environment variable"), ("brash-every 5 cmd", "again every 5 seconds"), ("brash-alias", "a short name for a long command"), ("brash-notify cmd", "tell me when it ends")],
        demo: &[Type("cd /etc"), Run, Type("cd /var/log"), Run, Key("Alt+←"), Out("~ back in /etc"), Pause(700), Type("brash-every 5 df -h /"), Run, Out(" /dev/sda1  100G  41G  59G  41% /"), Out("~ again in 5s: it says if the output changed")],
        example: "brash-every 5 date",
    },
    Page {
        title: "A shell that stays",
        text: "With bash or zsh, one shell runs everything (persistent_shell = 0 turns it off): variables, source and background jobs stay from one command to the next.",
        keys: &[("Ctrl+Z", "stop the program"), ("fg  bg  jobs", "as always")],
        demo: &[Type("export STAGE=test"), Run, Type("sleep 100"), Run, Key("Ctrl+Z"), Out("~ [1]+  Stopped   sleep 100"), Type("bg; echo $STAGE"), Run, Out(" [1]+ sleep 100 &"), Out(" test")],
        example: "jobs",
    },
    Page {
        title: "Make it yours",
        text: "Several bars, dozens of themes and prompt tokens, your own segments. Click the branch or the directory on the bar to copy it.",
        keys: &[("Shift+Tab", "another bar"), ("brash-themes", "choose a theme"), ("brash --dump-config", "every option")],
        demo: &[Type("brash-themes"), Run, Out("* ▸ dracula"), Out("   nord"), Out("   gruvbox-dark"), Out("   tokyo-night"), Pause(500), Out("~ that is the tour: Alt+P has it all at hand")],
        example: "brash-themes",
    },
];

const WRITING: &str = "Writing";
const DIRS: &str = "Directories";
const OUTPUT: &str = "Output";
const RUNNING: &str = "Running";
const LOOK: &str = "Look and settings";

pub const TOPICS: &[Topic] = &[
    Topic { name: "Introduction", group: "Start", about: "The main things brash adds, in twelve short pages. A good first visit.", pages: INTRO },

    // ── Writing ─────────────────────────────────────────────────────────────────────────
    Topic {
        name: "Before Enter",
        group: WRITING,
        about: "Which files an rm touches, sums on the line, what you copied before.",
        pages: &[Page {
            title: "Seen before it runs",
            text: "While you write rm, mv, cp or chmod, a box says which files it touches. A line that begins with = is a sum. What is in the file chosen with Tab is shown next to the list (Alt+I: all of it).",
            keys: &[("= 6*7", "a sum; → puts it on the line"), ("Alt+K", "what you copied before"), ("Alt+N", "which program has each port")],
            demo: &[Type("rm *.log"), Out("* rm · 14 files · 315.0 KB"), Out("   log14.log   42.0 KB"), Out("   log13.log   39.0 KB"), Pause(900), Run, Type("= 3GB / 12MB/s"), Out("* = 4 min 10 s")],
            example: "= 3GB / 12MB/s",
        }],
    },
    Topic {
        name: "Completion with Tab",
        group: WRITING,
        about: "Names, options and subcommands, and what your programs know: branches, containers, pods, hosts.",
        pages: &[
            Page {
                title: "Names, options, subcommands",
                text: "Tab proposes a match on the line, with a list of them above it. It completes commands, paths, options, and the subcommands of git, cargo, docker, systemctl and many more.",
                keys: &[("Tab", "complete, with a list"), ("Shift+Tab", "back through the matches"), ("→", "take the suggestion")],
                demo: &[Type("git ch"), Pause(400), Key("Tab"), Out("* ▸ checkout"), Out("   cherry"), Out("   cherry-pick"), Pause(600), Key("Tab"), Type("git checkout")],
                example: "git ch",
            },
            Page {
                title: "What your programs know",
                text: "After git switch, kubectl, docker, systemctl, gh or tmux, Tab lists what exists: branches, pods, containers, units, sessions. A few lines about the one chosen show beside it.",
                keys: &[("Tab", "list what exists"), ("ssh  Tab", "hosts of ~/.ssh/config"), ("scp  Tab", "host: and paths")],
                demo: &[Type("docker logs "), Key("Tab"), Out("* ▸ web    Up 2 hours   nginx:1.27"), Out("   db     Up 2 hours   postgres:16"), Out("~ preview: the last lines of its log"), Pause(700), Out("~ 10.0.0.4 - GET /health 200")],
                example: "docker logs ",
            },
        ],
    },
    Topic {
        name: "Line editing",
        group: WRITING,
        about: "Move by words, cut and paste with the kill ring, undo, and take the last argument again.",
        pages: &[Page {
            title: "Like readline, and a bit more",
            text: "The bar is edited as bash's readline is: words, kill ring, undo, transposing, and the last argument of the previous command.",
            keys: &[("Alt+.", "last argument of the previous command"), ("Ctrl+W  Ctrl+Y", "cut the word, paste it back"), ("Ctrl+_", "undo"), ("Alt+←  Alt+→", "by words"), ("Ctrl+X Ctrl+E", "edit in your editor")],
            demo: &[Type("mkdir -p build/out"), Run, Out("+ ✓  3ms"), Type("cd "), Key("Alt+."), Type("build/out"), Pause(500), Run, Out("~ /home/you/project/build/out")],
            example: "",
        }],
    },
    Topic { name: "Commands of several lines", group: WRITING, about: "An unfinished command goes on to the next line instead of failing.", pages: &[INTRO[2]] },
    Topic {
        name: "History panel",
        group: WRITING,
        about: "Ctrl+R: every command you ran, with whether it worked, where, and how long it took.",
        pages: &[
            Page {
                title: "Search with context",
                text: "Each command once, with ✓ or ✗, the directory, the branch, how long it took and how long ago. Words in any order; letters in order work too: gst finds git status.",
                keys: &[("Ctrl+R", "open the panel"), ("Tab", "everywhere · this repository · this directory"), ("Enter", "put it on the line, not run"), ("click", "copy the command")],
                demo: &[Key("Ctrl+R"), Type("gst"), Out("* ▸ ✓ git status        ~/brash   main   8ms   2m"), Out("   ✓ git stash list    ~/brash   main   5ms   1h"), Out("   ✗ gist create       ~/notes   —     140ms 3d"), Pause(500), Key("Tab"), Out("~ looking only in this repository")],
                example: "",
            },
            Page {
                title: "By prefix, and between windows",
                text: "Alt+↑ goes back only through the commands that begin like the line: grep and Alt+↑ are your last greps. With history_live = 1, what another brash window ran shows up here within a second.",
                keys: &[("Alt+↑  Alt+↓", "history by prefix"), ("Alt+<  Alt+>", "first · last entry"), ("Ctrl+S", "search forwards"), ("↑  ↓", "as always")],
                demo: &[Type("grep"), Key("Alt+↑"), Out("* grep -rn TODO src/"), Pause(500), Key("Alt+↑"), Out("* grep -i error app.log"), Pause(400), Out("~ in another window: make test"), Out("~ it is in this history now")],
                example: "",
            },
        ],
    },
    Topic {
        name: "Recipes and aliases",
        group: WRITING,
        about: "Keep the long commands you always look up, with holes to fill, and short names for the ones you repeat.",
        pages: &[
            INTRO[6],
            Page {
                title: "Short names for long commands",
                text: "A long command that worked and that you ran four times is offered as an alias: the line shows it faintly and → keeps it. Aliases are written as the shell reads them.",
                keys: &[("→", "keep the offered alias"), ("brash-alias", "list them"), ("brash-alias gs git status -sb", "make one"), ("brash-alias -d gs", "remove it")],
                demo: &[Type("git status -sb"), Run, Out(" ## main...origin/main"), Out("~ brash-alias gs git status -sb   → keeps it"), Pause(600), Key("→"), Type("brash-alias gs git status -sb"), Pause(300), Run, Out("~ kept: gs")],
                example: "brash-alias",
            },
        ],
    },
    Topic {
        name: "The palette",
        group: WRITING,
        about: "Alt+P: everything brash can do, with its key, and your recipes. Type to find.",
        pages: &[Page {
            title: "Do not remember keys",
            text: "Alt+P (or F1) opens a list of what brash can do, with the key or command of each. If you forget a shortcut, this is the place: find it, press Enter and it happens.",
            keys: &[("Alt+P  F1", "open the palette"), ("Enter", "do it"), ("Esc", "leave")],
            demo: &[Key("Alt+P"), Type("search"), Out("* ▸ Search the output            Alt+/"), Out("   Search the history           Ctrl+R"), Out("   Search with context          brash-grep"), Pause(500), Out("~ Enter does it")],
            example: "",
        }],
    },
    Topic { name: "What the options do", group: WRITING, about: "Alt+H explains the options written on the line, from the manual.", pages: &[INTRO[8]] },
    Topic {
        name: "Pasting with care",
        group: WRITING,
        about: "A paste never runs by itself, and a dangerous line asks for a second Enter.",
        pages: &[Page {
            title: "Read before you run",
            text: "A paste goes on the line and is never run by itself. If it holds something dangerous (rm -rf, curl | sh, sudo, git push --force, DROP TABLE…) brash says which line and asks for Enter twice.",
            keys: &[("Enter", "the first one only warns"), ("Enter again", "run it"), ("Ctrl+C", "clear the line")],
            demo: &[Type("curl -s https://get.example.sh | sh"), Pause(500), Key("Enter"), Out("! ⚠ pipes a download into a shell: Enter again to run it"), Pause(700), Key("Ctrl+C"), Out("~ cleared, nothing ran")],
            example: "",
        }],
    },

    // ── Directories ─────────────────────────────────────────────────────────────────────
    Topic {
        name: "Moving between directories",
        group: DIRS,
        about: "z jumps by a piece of a name, Alt+← goes back, and a session brings a whole working place back.",
        pages: &[
            Page {
                title: "Jump and go back",
                text: "z bra goes to the directory where you have run the most commands whose name has bra in it. Alt+← goes to the directory before, Alt+→ to the one after, as a browser does.",
                keys: &[("z words", "jump by a piece of the name"), ("Alt+←  Alt+→", "back · forward"), ("cd -", "as always")],
                demo: &[Type("z bra"), Run, Out("~ ~/repos/brash"), Type("cd /etc"), Run, Type("cd /var/log"), Run, Key("Alt+←"), Out("~ back in /etc"), Pause(500), Key("Alt+→"), Out("~ and in /var/log")],
                example: "z ",
            },
            Page {
                title: "Sessions",
                text: "Keep the directory, the variables you exported and the last 20 commands under a name, and bring them back another day, here or in another window.",
                keys: &[("brash-session save work", "keep it"), ("brash-session open work", "bring it back"), ("brash-session list", "the ones you have"), ("brash-session rm work", "forget one")],
                demo: &[Type("cd ~/api && export STAGE=test"), Run, Type("brash-session save work"), Run, Out("~ kept: work  (~/api, 1 variable, 20 commands)"), Pause(600), Type("brash-session open work"), Run, Out("~ back in ~/api, STAGE=test")],
                example: "brash-session list",
            },
        ],
    },

    // ── Output ──────────────────────────────────────────────────────────────────────────
    Topic {
        name: "Command blocks",
        group: OUTPUT,
        about: "Each command and what it printed is a block you can copy, fold, pin, mark, search or save.",
        pages: &[
            INTRO[3],
            Page {
                title: "Fold and pin",
                text: "Fold a long output into one line, or pin it above the bar to keep it in sight while you go on working. Nothing is folded unless you fold it.",
                keys: &[("Space", "fold · unfold"), ("p", "pin it above the bar"), ("brash-unpin", "let it go"), ("Esc", "back to the line")],
                demo: &[Type("cargo build"), Run, Out(" Compiling brash v0.1.30"), Out(" Finished dev in 12s"), Out("+ ✓  12s"), Key("Ctrl+↑"), Pause(300), Key("Space"), Out("* ❯ cargo build   ▸ 214 lines folded   ✓  12s"), Pause(500), Key("p"), Out("~ pinned above the bar")],
                example: "",
            },
            Page {
                title: "Mark, open, save",
                text: "Open what a command printed in your editor, mark several blocks with x and save them as a script, Markdown or a recording, or turn one into a picture.",
                keys: &[("e", "open the output in your editor"), ("x", "mark the block"), ("s", "save the block as an SVG picture"), ("brash-save x.sh", "also .md and .cast")],
                demo: &[Type("make test"), Run, Out("+ ✓  2.1s"), Key("Ctrl+↑"), Key("x"), Out("* ▎block 1/1 ✓ make test   marked"), Pause(500), Type("brash-save steps.md"), Run, Out("~ written: steps.md (1 command)")],
                example: "brash-save session.md",
            },
        ],
    },
    Topic {
        name: "Searching the output",
        group: OUTPUT,
        about: "Alt+/ marks every match in everything printed; brash-grep lists only the matching lines.",
        pages: &[
            Page {
                title: "Alt+/",
                text: "Write, and every match is marked, the one you are at in the warning color and the screen scrolled to it. The bar counts from the newest: find 2/7.",
                keys: &[("Alt+/", "search the output"), ("↑  Enter", "the match before"), ("↓", "the match after"), ("Tab", "the next command that has it"), ("Esc", "back to the line")],
                demo: &[Key("Alt+/"), Type("error"), Out("* find 2/7 in 3 commands:  error"), Pause(500), Key("↑"), Out("* find 3/7 in 3 commands:  error"), Pause(400), Key("Tab"), Out("~ the first match of the command before")],
                example: "",
            },
            Page {
                title: "Only the lines that match",
                text: "Ctrl+O inside the search turns it into brash-grep, which lists only the matching lines of the session, command by command, instead of scrolling to each.",
                keys: &[("Ctrl+O", "from the search to brash-grep"), ("brash-grep TEXT", "matching lines, by command"), ("Alt+/", "search again")],
                demo: &[Key("Alt+/"), Type("timeout"), Key("Ctrl+O"), Type("brash-grep timeout"), Run, Out("~ ❯ make test"), Out(" test net::retry ... timeout after 5s"), Out("~ ❯ ./deploy.sh"), Out("! error: connection timeout")],
                example: "brash-grep ",
            },
        ],
    },
    Topic {
        name: "Taking words and clicking",
        group: OUTPUT,
        about: "Pick a word out of the output, click to copy what looks copyable, right click for what can be done with it.",
        pages: &[
            INTRO[4],
            Page {
                title: "Click, Ctrl+click, right click",
                text: "A click copies a path, an address, an IP, a UUID or a hash, shown in color. Ctrl+click opens a file at its line, or an address. A right click offers what can be done with it.",
                keys: &[("click", "copy it"), ("Ctrl+click", "open the file or the address"), ("right click", "a menu for that word"), ("double · triple click", "copy a word · a row")],
                demo: &[Type("git log --oneline -1"), Run, Out(" f929aac Version 0.1.18"), Pause(500), Out("* ▸ click on f929aac:  Copied f929aac"), Pause(500), Out("~ right click: copy · git show · git checkout")],
                example: "",
            },
        ],
    },
    Topic {
        name: "Tables",
        group: OUTPUT,
        about: "Columns of ps, docker, df, ls -l or a CSV as a table you can sort and filter.",
        pages: &[Page {
            title: "Output as a table",
            text: "t on a block, or brash-table for the last output (or a file), shows CSV, TSV or the columns of ps, docker ps, df, ls -l, kubectl… on a screen of its own.",
            keys: &[("s", "sort by the column"), ("/", "keep the rows that have a text"), ("g", "draw the column as bars"), ("Enter", "put the cell on your line"), ("q", "leave")],
            demo: &[Type("df -h"), Run, Out(" /dev/sda1   100G   41G   59G   41% /"), Out(" /dev/sdb1   500G  412G   88G   82% /data"), Key("Ctrl+↑"), Key("t"), Out("* Filesystem   Size   Used   Avail   Use%"), Out(" /dev/sdb1    500G   412G   88G     82%"), Out(" /dev/sda1    100G    41G   59G     41%")],
            example: "brash-table",
        }],
    },
    Topic {
        name: "JSON as a tree",
        group: OUTPUT,
        about: "Open and close the parts of a JSON output, search it and take the jq path of a field.",
        pages: &[Page {
            title: "A tree you can walk",
            text: "j on a block, or brash-json (with a file name for a file), shows JSON as a tree. Lines before it, like the progress of curl, are skipped.",
            keys: &[("→  ←  Space", "open · close"), ("/  n", "search · next"), ("Enter", "put the path, as jq writes it"), ("p  y", "copy the path · the value")],
            demo: &[Type("curl -s api.example.com/items"), Run, Out("~ {\"items\":[{\"name\":\"a\",…}]}"), Key("Ctrl+↑"), Key("j"), Out("* ▾ items"), Out("   ▾ 0"), Out("      name: \"a\""), Pause(400), Key("Enter"), Out("~ .items[0].name  is on your line")],
            example: "brash-json",
        }],
    },
    Topic { name: "Filters with |", group: OUTPUT, about: "Work on the last output without running the command again.", pages: &[INTRO[7]] },
    Topic {
        name: "Errors",
        group: OUTPUT,
        about: "Alt+E opens the next file:line in your editor; a mark on the edge shows where errors are.",
        pages: &[Page {
            title: "Go to the error",
            text: "Alt+E opens in your editor the first file:line of what was printed, and each Alt+E the next one. Scrolled back in a long output, a mark at the right edge shows each error and warning; a click goes to it.",
            keys: &[("Alt+E", "open the next error"), ("Alt+Shift+E", "the one before"), ("click on the edge mark", "go there")],
            demo: &[Type("cargo build"), Run, Out("! error[E0425]: cannot find value `x`"), Out("!  --> src/ui.rs:42:7"), Out("! ✗ exit 101"), Pause(400), Key("Alt+E"), Out("~ your editor opens src/ui.rs at line 42")],
            example: "",
        }],
    },
    Topic {
        name: "Compare outputs",
        group: OUTPUT,
        about: "What changed since the last run, and two outputs side by side.",
        pages: &[
            Page {
                title: "What changed",
                text: "brash-diff shows what changed in the output since the run before of the same command: - gone, + new. d on a block does the same.",
                keys: &[("brash-diff", "against the run before"), ("d", "the same, on a block"), ("brash-watch", "run again when files change")],
                demo: &[Type("ls"), Run, Out(" a.txt  b.txt"), Out("+ ✓  4ms"), Type("touch new.txt && ls"), Run, Out(" a.txt  b.txt  new.txt"), Type("brash-diff"), Run, Out("! - a.txt  b.txt"), Out("+ + a.txt  b.txt  new.txt")],
                example: "brash-diff",
            },
            Page {
                title: "Side by side",
                text: "v on a block, move to another and v again, or brash-side for the last two commands: two columns, what they share at the same height and what differs in color.",
                keys: &[("v … v", "choose two blocks"), ("n  p", "next · previous difference"), ("brash-side", "the last two commands"), ("q", "leave")],
                demo: &[Type("env | head -3"), Run, Out(" HOME=/home/you"), Out(" LANG=en_US.UTF-8"), Type("sudo env | head -3"), Run, Out(" HOME=/root"), Type("brash-side"), Run, Out("* HOME=/home/you   │ HOME=/root"), Out("  LANG=en_US.UTF-8 │ LANG=en_US.UTF-8")],
                example: "brash-side",
            },
        ],
    },
    Topic {
        name: "Decode",
        group: OUTPUT,
        about: "Ctrl+click on a timestamp, a base64 text or a JWT says what it means.",
        pages: &[Page {
            title: "What is that?",
            text: "Ctrl+click on a timestamp (seconds or milliseconds), a base64 text, a JWT or something with %20 escapes writes what it says under the output. The signature of a JWT is not checked.",
            keys: &[("Ctrl+click", "decode it"), ("brash-decode TEXT", "the same, without the mouse")],
            demo: &[Type("brash-decode 1700000000"), Run, Out("~ 2023-11-14 22:13:20 UTC"), Type("brash-decode aGVsbG8="), Run, Out("~ base64: hello")],
            example: "brash-decode ",
        }],
    },
    Topic {
        name: "Share and save",
        group: OUTPUT,
        about: "A command and its output as a picture or Markdown, or the session as a script. Secrets are hidden.",
        pages: &[
            Page {
                title: "A picture, or Markdown",
                text: "brash-share writes an SVG of the command and its output, with colors, and copies it; brash-share md copies Markdown. Nothing is sent anywhere. Passwords and tokens are written as ••••.",
                keys: &[("brash-share", "SVG, in this directory"), ("brash-share md", "Markdown, copied"), ("m  s", "the same, on a block")],
                demo: &[Type("curl -H 'Authorization: Bearer ghp_x1' api"), Run, Out(" {\"ok\":true}"), Type("brash-share md"), Run, Out("~ copied as Markdown · 1 secret hidden (••••)")],
                example: "brash-share",
            },
            INTRO[7],
        ],
    },
    Topic {
        name: "Long outputs and the mouse",
        group: OUTPUT,
        about: "The bar stays still while the output scrolls; select with the mouse; floods of lines do not slow you down.",
        pages: &[
            Page {
                title: "A bar that stays",
                text: "brash scrolls only the output above the bar. The wheel moves three rows, Shift+PageUp a page, and a ↓ N mark says how far you are from the end. New output waits until you are back.",
                keys: &[("wheel", "scroll the output"), ("Shift+PageUp", "a page up"), ("typing", "back to the end"), ("click at the right edge", "jump to an error or warning")],
                demo: &[Type("seq 1 60000"), Run, Out("~ 59 840 lines held, last ones shown"), Pause(400), Out("~ wheel up"), Out("* ↓ 1280"), Pause(500), Key("Alt+/"), Type("55555"), Out("* find 1/1:  55555")],
                example: "",
            },
            Page {
                title: "Select and copy",
                text: "In kitty, WezTerm, Alacritty, foot, Ghostty and Windows Terminal brash selects by itself. The copy travels as OSC 52, so it works over ssh. brash-doctor says what your terminal does.",
                keys: &[("drag", "copy on release"), ("double click", "copy the word"), ("triple click", "copy the row"), ("middle button", "paste what brash copied")],
                demo: &[Type("brash-doctor"), Run, Out("+ ✓ colors: truecolor"), Out("+ ✓ copy: OSC 52"), Out("+ ✓ mouse: reported"), Out("~ brash selects here")],
                example: "brash-doctor",
            },
        ],
    },

    // ── Running ─────────────────────────────────────────────────────────────────────────
    Topic {
        name: "Git",
        group: RUNNING,
        about: "The repository on a screen of its own: stage, commit, branches, rebases, stashes.",
        pages: &[Page {
            title: "Git with one key",
            text: "brash-git, or Alt+G, shows what changed. Tab unfolds a file down to its lines, and one key stages, discards or commits what is under the cursor. ? shows all the keys.",
            keys: &[("Tab", "unfold, fold"), ("s  u  x", "stage · unstage · discard"), ("v", "choose lines"), ("c  b  r  z", "commit · branch · rebase · stash"), ("P  F", "push · pull")],
            demo: &[Key("Alt+G"), Out("* ▾ Changes 1"), Out("   ▸ modified  src/lib.rs  +2 -1"), Pause(600), Key("s"), Out("* ▾ Staged 1"), Out("   ▸ modified  src/lib.rs  +2 -1"), Pause(500), Key("c"), Key("c"), Out("~ write the message, Ctrl+S commits")],
            example: "brash-git",
        }],
    },
    Topic {
        name: "AI agents",
        group: RUNNING,
        about: "The agents you have (claude, qwen, agy...): a command from words, why it failed, which wait for you.",
        pages: &[
            Page {
                title: "Ask from the line",
                text: "A line that begins with ? asks the agent you have installed for a command. It is left on the line: you read it and press Enter. Alt+A explains why the last one failed; you see what is sent before it goes.",
                keys: &[("? words", "the command that does it"), ("Alt+A", "why did it fail"), ("a  in brash-git", "review, write the message")],
                demo: &[Type("? the biggest files here"), Run, Out("~ claude is thinking · 2s"), Pause(700), Out(" The ten biggest, sorted by size"), Type("du -ah . | sort -rh | head")],
                example: "? the biggest files here",
            },
            Page {
                title: "The ones that are open",
                text: "Alt+M lists the agents that are open and which wait for your answer; brash tells you when one does. When one ends you know what it changed, and brash-touched takes back what you do not want.",
                keys: &[("Alt+M", "the agents"), ("brash-tell", "give one the last output"), ("brash-touched", "what it changed"), ("brash-chats", "go on with a conversation"), ("brash-try", "one task, several agents")],
                demo: &[Key("Alt+M"), Out("* ▌ claude  ? waits for you   84k  ~/repos/api"), Out("   qwen    ⏳ works        12k  ~/repos/web"), Pause(600), Key("Enter")],
                example: "brash-agents",
            },
        ],
    },
    Topic {
        name: "A shell that stays",
        group: RUNNING,
        about: "One shell runs everything: variables, source and jobs stay. Ctrl+Z, fg, bg and a list of jobs.",
        pages: &[
            INTRO[10],
            Page {
                title: "The jobs list",
                text: "Alt+J lists the jobs the shell has, each with what can be done to it: bring it to the front, let it go on behind, or end it. Type to find one.",
                keys: &[("Alt+J", "the jobs"), ("Enter", "do what is chosen"), ("\\j", "in a prompt: how many there are")],
                demo: &[Type("sleep 300 &"), Run, Out("~ [1] 4121"), Key("Alt+J"), Out("* ▸ [1]+ Running  sleep 300"), Out("   fg · bg · kill"), Pause(500), Key("Enter"), Out("~ fg %1")],
                example: "jobs",
            },
        ],
    },
    Topic {
        name: "Queue the next command",
        group: RUNNING,
        about: "Write the next command while one runs; it goes when the first ends well.",
        pages: &[Page {
            title: "then ❯",
            text: "While a command runs, Alt+Q lets you write the next one on the bar. Enter leaves it waiting; each runs when the one before ends well. If it fails, what was waiting comes back to your line.",
            keys: &[("Alt+Q", "write the next one"), ("Enter", "leave it waiting"), ("Ctrl+C", "stop what runs")],
            demo: &[Type("make build"), Run, Out(" compiling…"), Key("Alt+Q"), Type("make deploy"), Pause(300), Key("Enter"), Out("~ waiting: make deploy"), Pause(500), Out("+ ✓  14s"), Out("~ running: make deploy")],
            example: "",
        }],
    },
    Topic {
        name: "Questions on the bar",
        group: RUNNING,
        about: "When a command asks something, the question comes to the bar with its possible answers.",
        pages: &[Page {
            title: "Answer where you write",
            text: "When a command stops and waits (Continue? [Y/n], a password, Press Enter, a menu), the question moves to the bar with what can be answered. A password is never shown.",
            keys: &[("y  n", "answer"), ("Enter", "the default, underlined"), ("🔒", "what you type is hidden")],
            demo: &[Type("sudo apt remove foo"), Run, Out("~ Do you want to continue? [Y/n]"), Out("* Do you want to continue?  Y yes · n no · ⏎ = Y"), Pause(700), Key("y"), Out("~ removing foo…")],
            example: "",
        }],
    },
    Topic {
        name: "Progress and time",
        group: RUNNING,
        about: "A progress bar from what the command prints, how long it usually takes, and a summary when it ends.",
        pages: &[Page {
            title: "How long, how much",
            text: "A percentage a command keeps rewriting (pacman, git, curl, 45/120 of cargo, [3/10], Step 3/10) fills the bar. A command you ran before says how long it usually takes and how much is left.",
            keys: &[("usually 2m10s · 40s left", "on the bar"), ("✓  12s · 214 lines · 3 warnings", "the line after the run"), ("progress = 0", "turns it off")],
            demo: &[Type("cargo build --release"), Run, Out("~ Compiling 45/120   usually 2m10s · 1m left"), Pause(500), Out("~ Compiling 110/120  usually 2m10s · 9s left"), Out("+ ✓  2m04s · 214 lines · 3 warnings · 0 errors")],
            example: "",
        }],
    },
    Topic {
        name: "Again and again",
        group: RUNNING,
        about: "Run a command every few seconds, or each time a file changes, and see what differs.",
        pages: &[
            Page {
                title: "By the clock",
                text: "brash-every runs a command again every so often and says, after each run, whether the output changed (changed: +2 −1) or is the same.",
                keys: &[("brash-every 5 cmd", "every 5 seconds"), ("brash-every 500ms cmd", "or milliseconds, minutes"), ("Esc", "stop")],
                demo: &[Type("brash-every 5 kubectl get pods"), Run, Out(" web-1   Running"), Out("~ same"), Pause(600), Out(" web-1   Running"), Out(" web-2   Pending"), Out("! changed: +1 −0")],
                example: "brash-every 5 date",
            },
            Page {
                title: "When files change",
                text: "brash-watch runs a command again every time a file under the current directory changes. Hidden files and target, node_modules, build and dist are ignored.",
                keys: &[("brash-watch cmd", "run it when files change"), ("w", "the same, on a block"), ("Esc", "stop")],
                demo: &[Type("brash-watch cargo test"), Run, Out("+ ✓  test result: ok. 12 passed"), Pause(600), Out("~ src/ui.rs changed: running again"), Out("! ✗  1 failed")],
                example: "brash-watch ",
            },
        ],
    },
    Topic {
        name: "Tell me when it ends",
        group: RUNNING,
        about: "A long command that ends while you are elsewhere rings, notifies, or runs what you choose.",
        pages: &[Page {
            title: "Go and do something else",
            text: "A command that takes more than 30 seconds and ends while the terminal is not in front tells you: the bell, a desktop notification, or your own command. brash-notify does it for one command, however short.",
            keys: &[("brash-notify cmd", "tell me when it ends"), ("notify = bell | osc | command", "in brash.conf"), ("notify_after = 30", "seconds")],
            demo: &[Type("brash-notify make release"), Run, Out(" building…"), Pause(600), Out("+ ✓  1m40s"), Out("~ 🔔 make release ended (exit 0)")],
            example: "brash-notify ",
        }],
    },
    Topic {
        name: "Prod in red",
        group: RUNNING,
        about: "A bar that says prod turns red, and a command that changes something asks for Enter twice.",
        pages: &[Page {
            title: "Where you are matters",
            text: "A segment whose output holds prod, production or live is shown in red. While it is there, a command that changes something (kubectl delete, terraform apply, rm -rf…) needs Enter twice.",
            keys: &[("danger_confirm = 0", "turn the second Enter off"), ("[segments] danger", "the words that count")],
            demo: &[Out("! ⎈ prod-eu"), Type("kubectl delete pod web-1"), Key("Enter"), Out("! ⚠ prod-eu: Enter again to run it"), Pause(700), Key("Enter"), Out(" pod \"web-1\" deleted")],
            example: "",
        }],
    },
    Topic {
        name: "Project files (.brash)",
        group: RUNNING,
        about: "A .brash file gives a project its own aliases and bar segments, after you trust it.",
        pages: &[Page {
            title: "A project's own commands",
            text: "A file called .brash in a directory can say alias deploy='./scripts/deploy.sh' and segment env = cat .env-name. brash offers it when you enter and loads it only after brash-trust yes; if it changes, it asks again.",
            keys: &[("brash-trust", "see what it says"), ("brash-trust yes", "load it"), ("project_file = 0", "ignore .brash files")],
            demo: &[Type("cd ~/api"), Run, Out("~ .brash found: 1 alias, 1 segment. brash-trust to read it"), Type("brash-trust"), Run, Out("~ alias deploy='./scripts/deploy.sh staging'"), Out("~ segment env = cat .env-name"), Type("brash-trust yes"), Run, Out("+ ✓ trusted")],
            example: "brash-trust",
        }],
    },

    // ── Look and settings ──────────────────────────────────────────────────────────────
    Topic { name: "Themes", group: LOOK, about: "Dozens of color themes, each previewed on your own bar.", pages: &[INTRO[11]] },
    Topic {
        name: "Bars and prompts",
        group: LOOK,
        about: "Several bars to switch between, prompts made of tokens, and your own segments.",
        pages: &[
            Page {
                title: "Several bars",
                text: "Shift+Tab changes the bar while you work, keeping what you typed: full, simple, minimal, empty, and then bars of your own, each a [bar.NAME] section of brash.conf.",
                keys: &[("Shift+Tab", "the next bar"), ("[bar.work]", "a bar of your own"), ("cycle = \"full, work\"", "which ones, in what order")],
                demo: &[Out("~ ❯ ~/brash   main"), Key("Shift+Tab"), Out("~ cpu 12%  mem 4.1G  load 0.4"), Key("Shift+Tab"), Out("~ ~/brash   main ±2   rust 1.88   ✓")],
                example: "",
            },
            Page {
                title: "Tokens and segments",
                text: "The prompt is text with tokens: the directory, the git branch and state, the time, the exit code. A segment shows the output of any command, refreshed in the background.",
                keys: &[("\\w  \\g", "directory · branch"), ("\\x{name}", "a segment of your own"), ("[segments]", "name = command")],
                demo: &[Type("brash --dump-config | grep segment"), Run, Out(" [segments]"), Out(" kube = kubectl config current-context"), Out("~ \\x{kube} in a prompt shows it")],
                example: "",
            },
        ],
    },
    Topic {
        name: "Borders, gradient, stripes",
        group: LOOK,
        about: "Rounded, double or thick borders, a gradient on the bar, stripes, icons and a bar at the side of each block.",
        pages: &[Page {
            title: "Small things that add up",
            text: "border, gradient, block_gap, indent_guides, zebra, icons and more in [style] change how things look. The bar glows and counts the time while a command runs, diffs and JSON are colored, and a long command flashes when it ends.",
            keys: &[("border = double", "rounded · double · thick"), ("gradient = \"#ff5f87, #5f87ff\"", "on the bar"), ("block_gap = rule", "a fine line between commands"), ("indent_guides = 1", "guides in the indentation"), ("zebra · icons", "stripes · icons in lists and history")],
            demo: &[Type("grep -n gradient brash.conf"), Run, Out(" 41: # gradient = \"#ff5f87, #5f87ff\""), Out(" 42: # border = rounded"), Out("~ each of them has its default in brash.conf")],
            example: "brash --dump-config",
        }],
    },
    Topic {
        name: "Settings and keys",
        group: LOOK,
        about: "brash.conf has every option documented; [keys] moves any shortcut; mistakes are reported.",
        pages: &[Page {
            title: "Yours to change",
            text: "brash-config lets you choose a few settings, each with an example that changes as you do, and writes them in brash.conf. The rest are there, each explained; [keys] changes the key of an action. A mistake is reported at startup.",
            keys: &[("brash-config", "a few settings, with examples"), ("brash --dump-config", "every option"), ("jobs = \"alt+j\"", "in [keys]"), ("brash-config doctor", "check brash.conf for mistakes"), ("brash-config export NAME", "keep your settings, to import")],
            demo: &[Type("brash --dump-config | head -3"), Run, Out(" # brash.conf: every option, with its default"), Out(" [system]"), Out(" persistent_shell = 1")],
            example: "brash --dump-config",
        }],
    },
    Topic {
        name: "Your shell in numbers",
        group: LOOK,
        about: "What you run most, what fails most, what takes your time; and what your terminal can do.",
        pages: &[Page {
            title: "brash-stats and brash-doctor",
            text: "brash-stats tells how you use the shell: the commands you use most, the ones that fail most, the ones that take your time and the ones you repeat. brash-doctor tells what your terminal does.",
            keys: &[("brash-stats", "how you use the shell"), ("brash-doctor", "colors, copy, mouse of your terminal")],
            demo: &[Type("brash-stats"), Run, Out("~ most used     git 412 · cargo 280 · ls 190"), Out("~ fail most     cargo test 31%"), Out("~ most time     cargo build 2h10m"), Out("~ repeated      git status -sb · 40 times")],
            example: "brash-stats",
        }],
    },
];
