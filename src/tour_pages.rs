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

const START: &str = "Start";
const WRITING: &str = "Writing";
const DIRS: &str = "Directories and files";
const OUTPUT: &str = "Output";
const RUNNING: &str = "Running";
const GIT: &str = "Git";
const AI: &str = "AI agents";
const TMUX: &str = "tmux";
const LOOK: &str = "Look and settings";

pub const TOPICS: &[Topic] = &[
    Topic { name: "Introduction", group: START, about: "The main things brash adds, in twelve short pages. A good first visit.", pages: INTRO },
    Topic {
        name: "Every command",
        group: START,
        about: "All the commands of brash, by what they are for. / finds one by any word.",
        pages: &[
            Page {
                title: "Commands: the output",
                text: "What was printed, to use it again. Without a name of file they work on the last command.",
                keys: &[("brash-copy [-c] [N]", "copy the output, or the command (-c), of the Nth last"), ("brash-table [FILE]", "as a table"), ("brash-json [FILE]", "JSON as a tree"), ("brash-grep TEXT", "the lines that have it, by command"), ("brash-diff [N]", "what changed since another run"), ("brash-side", "the last two outputs, side by side"), ("brash-pin", "keep it above the bar (brash-unpin lets it go)"), ("brash-note TEXT", "a note about the last command"), ("brash-share [md]", "a picture, or Markdown"), ("brash-save FILE", "the session: .sh, .md or .cast"), ("brash-decode TEXT", "timestamps, base64, JWT")],
                demo: &[],
                example: "",
            },
            Page {
                title: "Commands: running",
                text: "Before, while and after a command runs.",
                keys: &[("brash-rehearse CMD", "try it in a copy of the folder"), ("brash-every [TIME] CMD", "again and again, by the clock"), ("brash-watch [CMD]", "again when a file changes"), ("brash-notify [CMD]", "tell me when it ends"), ("brash-timer 5m TEXT", "tell me when the time is up"), ("brash-ports [PORT]", "which program has each port"), ("brash-log [N] [TEXT]", "the record of what ran (audit_log = 1)"), ("brash-origin [FILE]", "which command made a file"), ("brash-script [FILE]", "the session as a clean script"), ("brash-river", "the day, hour by hour"), ("brash-stats", "how you use the shell")],
                demo: &[],
                example: "",
            },
            Page {
                title: "Commands: files, git and AI",
                text: "Those of git and of the agents open screens of their own; ? there shows the keys.",
                keys: &[("brash-peek FILE", "what is in a file or folder"), ("brash-git", "the repository; also log, prs, issues, blame"), ("brash-sky", "the commits as stars"), ("brash-repos", "all your repositories"), ("brash-why", "why did it fail"), ("brash-agents", "the agents that are open"), ("brash-tell", "give one the last output"), ("brash-touched", "what an agent changed"), ("brash-try A,B TASK", "one task for several agents"), ("brash-chats", "go on with a conversation")],
                demo: &[],
                example: "",
            },
            Page {
                title: "Commands: tmux and moving around",
                text: "The ones of tmux work only inside it. z, cd, pushd and popd move this shell.",
                keys: &[("brash-panes", "the panes that have brash"), ("brash-beside CMD", "run it in a pane beside"), ("brash-win [DIR]", "a new window here"), ("brash-send TARGET TEXT", "type it in another pane"), ("brash-grab TARGET [N]", "bring the output of another pane"), ("z WORDS", "jump by a piece of the name"), ("cd  pushd  popd", "as always; + and - are short for them"), ("brash-session", "save and open a working place"), ("clear  exit  quit", "the screen; leave"), ("export  unset", "the environment")],
                demo: &[],
                example: "",
            },
            Page {
                title: "Commands: yours, and brash itself",
                text: "What you keep, how it looks, and the program.",
                keys: &[("recipe", "commands with holes to fill"), ("brash-alias", "short names"), ("brash-clips", "what you copied before"), ("brash-config", "settings, with examples"), ("brash-themes", "choose a theme, or make one"), ("brash-trust", "the .brash file of a project"), ("brash-doctor", "what your terminal can do, and what is slow"), ("brash-tour WORDS", "this, at what you ask"), ("brash-update", "look for a new version"), ("brash-version", "the one you have")],
                demo: &[],
                example: "",
            },
        ],
    },
    Topic {
        name: "Every key",
        group: START,
        about: "All the shortcuts, by where they work. Those of [keys] in brash.conf can be moved.",
        pages: &[
            Page {
                title: "Keys: writing",
                text: "On the line. The palette (Alt+P) shows them too, as you have set them.",
                keys: &[("Tab  Shift+Tab", "complete, back; on its own Shift+Tab changes the bar"), ("→  End", "take the suggestion"), ("Alt+Enter", "a new line"), ("Ctrl+X Ctrl+E", "the line in your editor"), ("Ctrl+W  Alt+D", "cut the word before, after"), ("Ctrl+U  Ctrl+K", "cut to the start, to the end"), ("Ctrl+Y  Alt+Y", "paste what was cut, the one before"), ("Ctrl+_", "undo"), ("Ctrl+T  Alt+T", "swap letters, words"), ("Alt+U  Alt+L  Alt+C", "UPPER, lower, Capital"), ("Alt+.", "the last argument of the command before"), ("Alt+S", "sudo before the command"), ("Alt++", "move the number under the cursor")],
                demo: &[],
                example: "",
            },
            Page {
                title: "Keys: lists to choose from",
                text: "Each opens a list: type to find, Enter takes, Esc leaves.",
                keys: &[("Alt+P  F1", "the palette: everything"), ("Ctrl+R", "the history"), ("Alt+↑  Alt+↓", "history that begins like the line"), ("Alt+R", "your recipes"), ("Alt+K", "what you copied"), ("Alt+V", "environment variables"), ("Alt+O", "words of the output"), ("Alt+J", "jobs"), ("Alt+N", "ports"), ("Alt+I", "what is in the file"), ("Alt+M", "AI agents"), ("Alt+W", "panes of tmux"), ("Alt+H", "what the options do")],
                demo: &[],
                example: "",
            },
            Page {
                title: "Keys: the rest",
                text: "The output, running, and moving around.",
                keys: &[("Ctrl+↑", "choose a block of the output"), ("Alt+/", "search the output"), ("Alt+E  Alt+Shift+E", "open the next error, the one before"), ("Shift+PageUp", "scroll the output"), ("Alt+Z", "rehearse the line"), ("Alt+Q", "queue the next command"), ("Alt+X", "run the line in a pane beside"), ("Alt+A", "why did it fail"), ("Alt+G", "brash-git"), ("Alt+←  Alt+→", "directories, back and forward (empty line)"), ("Ctrl+Z", "stop the program"), ("Ctrl+L", "clear the screen"), ("Ctrl+D", "leave, on an empty line")],
                demo: &[],
                example: "",
            },
        ],
    },

    // ── Writing ─────────────────────────────────────────────────────────────────────────
    Topic {
        name: "Before Enter",
        group: WRITING,
        about: "Which files an rm, a mv or a chmod touches, before you run it.",
        pages: &[
            Page {
                title: "Seen before it runs",
                text: "While you write rm, mv, cp, chmod, git clean and the like, a box says how many files it touches, how big and which, first those that would be overwritten. Nothing is run to know it.",
                keys: &[("impact = panel", "a box; line: a few words; 0: nothing"), ("impact_confirm = 20", "from 20 files on, Enter twice to delete"), ("Alt+Z", "go further: try it apart")],
                demo: &[Type("rm *.log"), Out("* rm · 14 files · 315.0 KB"), Out("   log14.log   42.0 KB"), Out("   log13.log   39.0 KB"), Pause(900), Key("Ctrl+C"), Out("~ nothing ran")],
                example: "",
            },
        ],
    },
    Topic {
        name: "Sums on the line",
        group: WRITING,
        about: "= 3GB / 12MB/s: sums with sizes, times and units, as you write them.",
        pages: &[
            Page {
                title: "A line that begins with =",
                text: "The result shows as you write. It knows sizes, speeds, times, percentages, units and other bases, and ans is the last result.",
                keys: &[("Enter", "print it"), ("→", "put it on the line"), ("= 1h 30min + 45min", "times"), ("= 255 to hex", "bases, and units: = 10 km in mi"), ("= 200 - 10%", "percentages; sqrt, max, min...")],
                demo: &[Type("= 3GB / 12MB/s"), Out("* = 4 min 10 s"), Pause(700), Run, Type("= 100Mbps to MB/s"), Out("* = 12.5 MB/s"), Pause(500), Run],
                example: "= 3GB / 12MB/s",
            },
        ],
    },
    Topic {
        name: "Colors and suggestions",
        group: WRITING,
        about: "The line has colors as you write; the rest of it shows faintly, and → takes it.",
        pages: &[
            INTRO[1],
            Page {
                title: "The faint text",
                text: "After the cursor shows what you are most likely to want: what Tab would complete, or your last command that began so. After a failure, what you meant, or the same with sudo.",
                keys: &[("→  End", "take it"), ("command_preview = 0", "no text after the cursor"), ("suggest = 0", "no offers after a failure"), ("highlight = 0", "no colors")],
                demo: &[Type("ca"), Out("~ cat notes.txt"), Pause(600), Key("→"), Type("cat notes.txt"), Run, Out(" buy milk"), Out("+ ✓  2ms")],
                example: "cat ",
            },
        ],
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
            Page {
                title: "The files a program is for",
                text: "After a program, Tab puts first the files it opens: PDFs after evince, videos after mpv, archives after unzip. A text editor leaves pictures and binaries for the end.",
                keys: &[("[opens]", "your own: evince = \"pdf djvu !png\""), ("completion_anywhere = 1", "find also names that have it inside"), ("choosers = 0", "no lists from your programs")],
                demo: &[Type("evince "), Key("Tab"), Out("* ▸ report.pdf"), Out("   manual.djvu"), Out("   docs/"), Out("~  notes.txt")],
                example: "",
            },
            Page {
                title: "Hosts, scripts, targets",
                text: "ssh offers the hosts of your config, the latest you went to first. npm run lists the scripts of package.json, make and just their targets, kill the processes, mount the disks.",
                keys: &[("ssh  Tab", "hosts, and when you were there"), ("make  npm run  just", "what the project has"), ("kill  Tab", "processes, with CPU and time"), ("git add  Tab", "the files that changed")],
                demo: &[Type("ssh "), Key("Tab"), Out("* ▸ web-1     deploy@10.0.0.4     2d ago"), Out("   backup    root@10.0.0.9       3w ago"), Pause(500), Key("Enter"), Type("ssh web-1")],
                example: "make ",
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
    Topic {
        name: "sudo, variables, clipboard",
        group: WRITING,
        about: "Alt+S puts sudo, Alt+V an environment variable, Alt+K something you copied before.",
        pages: &[
            Page {
                title: "sudo with a key",
                text: "Alt+S puts sudo before what is written, or takes it off. On an empty line it brings the last command with sudo in front, to read it before Enter.",
                keys: &[("Alt+S", "sudo, on and off"), ("→", "take it when brash offers it after a failure")],
                demo: &[Type("apt install jq"), Run, Out("! ✗ permission denied"), Key("Alt+S"), Type("sudo apt install jq")],
                example: "",
            },
            Page {
                title: "Variables, and what you copied",
                text: "Alt+V lists the environment and puts $NAME on the line; what looks like a password shows as dots. Alt+K lists what you copied in brash. It is kept in memory only.",
                keys: &[("Alt+V", "environment variables"), ("Alt+K", "what you copied before (brash-clips)"), ("Enter", "put it on the line"), ("Ctrl+Y", "in Alt+K: copy it again"), ("clip_history = 50", "how many are kept; 0: none")],
                demo: &[Key("Alt+K"), Out("* ▸ 3f2a91c"), Out("   https://example.com/docs"), Out("   src/main.rs:42"), Pause(500), Key("Enter"), Type("git show 3f2a91c")],
                example: "brash-clips",
            },
        ],
    },
    Topic {
        name: "Pipes and numbers",
        group: WRITING,
        about: "How many lines go through each part of a pipe; numbers that move with the arrows.",
        pages: &[
            Page {
                title: "See the pipe while you write it",
                text: "With a | on the line, a box says how many lines go through each part, and the first that come out. Only commands known to do nothing but read are run; at any other it stops.",
                keys: &[("|", "the box opens by itself"), ("only with ⏎", "that part is not run to see it"), ("pipe_rows = 6", "lines shown"), ("pipe_view = 0", "turn it off")],
                demo: &[Type("cat log | grep error"), Out("* cat log     12 480 ━━━━━━━━━━━━"), Out("* grep error      37 ━━━━━"), Pause(900), Out(" 09:12 error: no route to host")],
                example: "ls -l | sort | head -5",
            },
            Page {
                title: "Numbers with the arrows",
                text: "Alt++ takes the number under the cursor and the arrows move it, within its limits where they are known: -crf, --quality, --jobs, --port...",
                keys: &[("Alt++", "take the number"), ("← →", "one by one"), ("↑ ↓", "ten by ten"), ("Tab", "the next number"), ("Enter  Esc", "leave it so · as it was")],
                demo: &[Type("ffmpeg -i in.mp4 -crf 23 out.mp4"), Key("Alt++"), Out("~ 0 ━━━━━━━●─────── 51"), Key("→"), Type("ffmpeg -i in.mp4 -crf 24 out.mp4"), Out("~ 0 ━━━━━━━━●────── 51")],
                example: "ls | head -20",
            },
        ],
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
            Page {
                title: "!! and company",
                text: "!! is the last command, !$ its last word, !git the last that began so, ^old^new the last with a change. Enter writes them out on the line, and a second Enter runs it: you read what is going to run.",
                keys: &[("!!  !-2", "the last one, two ago"), ("!$  !^  !*", "last word, first, all the arguments"), ("!git", "the last that began with git"), ("^old^new", "the last, changed"), ("history_expand = 0", "leave them to the shell")],
                demo: &[Type("systemctl restart nginx"), Run, Out("! ✗ access denied"), Type("sudo !!"), Key("Enter"), Type("sudo systemctl restart nginx"), Out("~ Enter again runs it")],
                example: "",
            },
            Page {
                title: "The history of the project",
                text: "↑ goes first through what you ran in this repository, and then through the rest. A command with a space before it is not kept.",
                keys: &[("history_scope = all", "everything, as always"), ("history_size = 2000", "how many are kept"), ("space before", "not kept anywhere")],
                demo: &[Type("cd ~/repos/web"), Run, Key("↑"), Type("npm run dev"), Pause(500), Key("↑"), Type("npm test")],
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
            Page {
                title: "At hand, and for one machine",
                text: "Alt+R lists your recipes and puts one on the line; Tab goes from one hole to the next. An alias can be only for this machine, so your dotfiles serve in all.",
                keys: &[("Alt+R", "the recipes"), ("recipe rm NAME", "forget one"), ("brash-alias --host NAME CMD", "only in this machine"), ("suggest = 0", "stop the offers")],
                demo: &[Key("Alt+R"), Out("* ▸ dsh    docker exec -it {{container}} bash"), Out("   find   find . -name '{{what}}'"), Key("Enter"), Type("docker exec -it ‹container› bash")],
                example: "recipe",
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
            Page {
                title: "A stack of directories",
                text: "pushd keeps where you are and goes to another; popd comes back. + and - are short names for them.",
                keys: &[("pushd DIR  + DIR", "keep this one and go"), ("popd  -", "come back"), ("cd -", "the one before"), ("cd DIR && cmd", "go, and run it there")],
                demo: &[Type("+ /etc"), Run, Out("~ /etc ~/code"), Type("-"), Run, Out("~ ~/code")],
                example: "",
            },
        ],
    },

    Topic {
        name: "What is in a file",
        group: DIRS,
        about: "Beside the list of Tab, and with Alt+I: text, folders, archives, tables, PDF, pictures, songs...",
        pages: &[
            Page {
                title: "Beside the list",
                text: "What is in the file chosen with Tab shows next to the list: code in colors, folders, archives, CSV, JSON, logs, programs, certificates, fonts and pictures.",
                keys: &[("previews = all", "or some: text dirs archives pdf..."), ("preview_rows = 14", "how tall"), ("images = auto", "pictures; 0: none"), ("preview_secrets = 0", ".env and the like are not shown")],
                demo: &[Type("cat "), Key("Tab"), Out("* ▸ data.zip    │ 12 files · 3.1 MB"), Out("   notes.md    │ src/  README.md  build.sh"), Out("   photo.png   │ all inside one folder")],
                example: "cat ",
            },
            Page {
                title: "On a screen of its own",
                text: "Alt+I, or brash-peek, shows all of it. The arrows go to the files beside it, Enter goes into a folder.",
                keys: &[("Alt+I", "the file chosen, or under the cursor"), ("↑ ↓  ← →", "move · the files beside"), ("Enter  Backspace", "into a folder · out of it"), ("e", "open it in your editor"), ("q", "leave")],
                demo: &[Type("brash-peek server.crt"), Run, Out(" example.com"), Out("+ good for 61 days"), Out("~ by Let's Encrypt")],
                example: "brash-peek .",
            },
        ],
    },
    Topic {
        name: "Where a file comes from",
        group: DIRS,
        about: "brash-origin: which command made a file, when, and from which others.",
        pages: &[
            Page {
                title: "The command that made it",
                text: "brash remembers which files each command changed. brash-origin says which made this one, from which files, and what made each of those.",
                keys: &[("brash-origin FILE", "where it comes from"), ("brash-origin --again FILE", "its command, on the line"), ("brash-origin", "the files that are known"), ("origins = 0", "keep nothing")],
                demo: &[Type("brash-origin report.pdf"), Run, Out("+ ✓ python make.py clean.csv"), Out("   └─ clean.csv"), Out("~      sort data.csv > clean.csv")],
                example: "brash-origin",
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
                title: "Write a note",
                text: "A note about a command is seen under it, and next to it in the history panel, which finds the command by the words of the note, also another day.",
                keys: &[("n", "write it, or change it"), ("brash-note TEXT", "about the last command"), ("brash-note -d", "take it away"), ("brash-note", "all of them"), ("Ctrl+R", "find it by its words")],
                demo: &[Type("systemctl reload nginx"), Run, Out("+ ✓  80ms"), Key("Ctrl+↑"), Key("n"), Type("brash-note this fixed it"), Run, Out("*   ✎ this fixed it"), Pause(500), Key("Ctrl+R"), Type("fixed"), Out("~ ▸ ✓ systemctl reload nginx  ✎ this fixed it")],
                example: "brash-note",
            },
            Page {
                title: "Mark, open, save",
                text: "Open what a command printed in your editor, mark several blocks with x and save them as a script, Markdown or a recording, or turn one into a picture.",
                keys: &[("e", "open the output in your editor"), ("x", "mark the block"), ("s", "save the block as an SVG picture"), ("brash-save x.sh", "also .md and .cast")],
                demo: &[Type("make test"), Run, Out("+ ✓  2.1s"), Key("Ctrl+↑"), Key("x"), Out("* ▎block 1/1 ✓ make test   marked"), Pause(500), Type("brash-save steps.md"), Run, Out("~ written: steps.md (1 command)")],
                example: "brash-save session.md",
            },
            Page {
                title: "Straight from a block",
                text: "With a block chosen (Ctrl+↑), one letter does the rest. A box over the bar lists them all.",
                keys: &[("t  j", "as a table · as a JSON tree"), ("d  v", "compare with before · side by side"), ("|", "give it to another command"), ("w", "run it again when files change"), ("?  a", "ask your AI · give it to an agent")],
                demo: &[Key("Ctrl+↑"), Out("* ▌ ❯ docker ps"), Key("t"), Out("~ NAME   STATUS       PORTS"), Out("  web    Up 2 hours   80"), Out("  db     Up 2 hours   5432")],
                example: "",
            },
            Page {
                title: "Copy without choosing",
                text: "brash-copy copies what the last command printed, or the command itself, or those of some commands ago.",
                keys: &[("brash-copy", "the last output"), ("brash-copy 2", "the one before"), ("brash-copy -c", "the command")],
                demo: &[Type("ip route"), Run, Out(" default via 10.0.0.1"), Type("brash-copy"), Run, Out("~ Copied 21 characters")],
                example: "brash-copy",
            },
        ],
    },
    Topic {
        name: "Colors with a meaning",
        group: OUTPUT,
        about: "Builds, logs, diffs and JSON have colors; big sizes and long times get warmer.",
        pages: &[
            Page {
                title: "The colors of a build",
                text: "What make, cmake, ninja, gcc, clang, the linker and other compilers print: the place, the error or the warning, the source, the commands and how far it is, each in its color. What they color themselves stays.",
                keys: &[("build_colors = 0", "turn it off"), ("Alt+E", "go through the errors in the editor")],
                demo: &[Type("make"), Run, Out("~cc -O2 -Wall -c app.c -o app.o"), Out("!app.c:4:9: error: 'x' undeclared"), Out("~    4 |     return x;"), Out("!      |            ^"), Out("!make: *** [Makefile:2: app.o] Error 1")],
                example: "make",
            },
            Page {
                title: "The heat of the numbers",
                text: "Sizes, times and, in df or docker, percentages have a color that goes with how much they are. What has a color of its own keeps it. All of it can be turned off in [style].",
                keys: &[("heat = 0", "numbers without heat"), ("log_colors = 0", "errors and warnings in logs"), ("syntax_colors = 0", "diffs and JSON"), ("mark_copyable = 0", "what a click copies")],
                demo: &[Type("du -h"), Run, Out("~ 4.0K  notes"), Out(" 82M   target/debug"), Out("! 9.1G  target")],
                example: "du -h",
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
            Page {
                title: "Not as the last time",
                text: "When a command runs again in the same directory, what is new is lit as it comes, and its result says how much. The outputs are kept in memory only.",
                keys: &[("· 2 other than last time", "next to the result"), ("brash-diff list", "the runs before"), ("brash-diff 3", "against the third of them"), ("remember_output = 0", "turn it off")],
                demo: &[Type("kubectl get pods"), Run, Out(" web-1  Running"), Out("* web-2  Running"), Out("+ ✓  80ms  · 1 other than last time")],
                example: "",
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
            Page {
                title: "Passwords stay out",
                text: "In what is made to share or kept, what looks like a password, a token or a private key is written as dots, and brash says how many. It goes by their shape: look at what you pass on.",
                keys: &[("hide_secrets = 0", "turn it off"), ("space before", "a command that is not kept at all"), ("c  y  the mouse", "copy things as they are")],
                demo: &[Type("mysql -phunter2 shop"), Run, Type("brash-share md"), Run, Out(" mysql -p•••• shop"), Out("~ 1 secret hidden")],
                example: "",
            },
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
        name: "A rehearsal",
        group: RUNNING,
        about: "Alt+Z runs the line in a copy of the folder and shows what it would change.",
        pages: &[
            Page {
                title: "Try it before you do it",
                text: "Alt+Z runs the line in a copy of this folder, with no network and nothing else in reach. You see which files it would add, change and take away.",
                keys: &[("Alt+Z  brash-rehearse", "rehearse the line"), ("Enter", "do it for real, with those same files"), ("space  a", "leave a file out · all or none"), ("← →", "read the changes"), ("Esc", "throw it away")],
                demo: &[Type("sed -i s/80/8080/ *.conf"), Key("Alt+Z"), Out("* ● ~ app.conf    21 B"), Out("! - port = 80"), Out("+ + port = 8080"), Pause(800), Key("Enter"), Out("~ done for real: 1 change")],
                example: "",
            },
            Page {
                title: "What it cannot do",
                text: "What needs the network, root or other programs fails in a rehearsal, and only the folder (the repository, if there is one) is kept. Where the system cannot set it apart it says so, and runs nothing.",
                keys: &[("+  ~  −", "new · changed · taken away"), ("Ctrl+C", "stop it: nothing is kept")],
                demo: &[Type("npm install"), Key("Alt+Z"), Out("! npm error network EAI_AGAIN"), Out("~ nothing was changed")],
                example: "",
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
        pages: &[
            Page {
                title: "How long, how much",
                text: "A percentage a command keeps rewriting (pacman, git, curl, 45/120 of cargo, [3/10], Step 3/10) fills the bar. A command you ran before says how long it usually takes and how much is left.",
                keys: &[("usually 2m10s · 40s left", "on the bar"), ("✓  12s · 214 lines · 3 warnings", "the line after the run"), ("progress = 0", "turns it off")],
                demo: &[Type("cargo build --release"), Run, Out("~ Compiling 45/120   usually 2m10s · 1m left"), Pause(500), Out("~ Compiling 110/120  usually 2m10s · 9s left"), Out("+ ✓  2m04s · 214 lines · 3 warnings · 0 errors")],
                example: "",
            },
            Page {
                title: "Slower than usual",
                text: "A command that takes much longer than the times before says so next to its result.",
                keys: &[("slow_note = 2", "how many times its usual time; 0: never"), ("block_time · run_timer", "more about time, in [style]")],
                demo: &[Type("make"), Run, Out(" done"), Out("+ ✓  40s  · usually 12s (3.3× slower)")],
                example: "",
            },
        ],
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
        name: "Timers",
        group: RUNNING,
        about: "brash-timer 5m \"look at the deploy\" tells you when the time is up.",
        pages: &[
            Page {
                title: "When the time is up",
                text: "It tells you on the bar, in the output, and with the bell or the notification you have chosen.",
                keys: &[("brash-timer 5m TEXT", "90, 30s, 5m, 2h are times"), ("brash-timer", "list them"), ("brash-timer stop", "take them away")],
                demo: &[Type("brash-timer 5m \"look at the deploy\""), Run, Out("~ in 5 min: look at the deploy"), Pause(700), Out("* ⏰ look at the deploy")],
                example: "brash-timer 5m \"tea\"",
            },
        ],
    },
    Topic {
        name: "Ports",
        group: RUNNING,
        about: "Alt+N: which program has each port; open it, go to its directory, end it.",
        pages: &[
            Page {
                title: "Who has that port?",
                text: "The ports something listens on, with the program, its directory and its number, yours first. Enter offers what can be done with it.",
                keys: &[("Alt+N", "the ports"), ("brash-ports 8080", "begin at that one"), ("Enter", "open in the browser, go there, end it")],
                demo: &[Type("brash-ports 3000"), Run, Out("* ▸ 3000   node server.js   ~/repos/web   4121"), Key("Enter"), Out("   open http://localhost:3000"), Out("   go to ~/repos/web"), Out("   end it")],
                example: "brash-ports",
            },
        ],
    },
    Topic {
        name: "The day and the session",
        group: RUNNING,
        about: "brash-river draws your day; brash-script makes a clean script; brash-log is the record.",
        pages: &[
            Page {
                title: "The day as a river",
                text: "A row for each hour, higher where something ran, in the color of its project and red where it failed.",
                keys: &[("← →", "from command to command"), ("f", "the next that failed"), ("p  n", "another day"), ("Enter", "put it on the line")],
                demo: &[Type("brash-river"), Run, Out(" 09:00 ▁▁▂▃▅▆▆▆▆▅▃▂▁▁▁▂▃▅▃▂▁"), Out("! 10:00 ▁▁▁▁▂▃▅▃▂▁▁▁▁▁▁▁▁▁▁▁▁"), Out(" 11:00 ▁▂▃▆▆▆▆▆▆▆▆▆▆▆▅▃▂▁▁▁▁")],
                example: "brash-river",
            },
            Page {
                title: "The session as a script",
                text: "brash-script leaves out what failed and what only looked, adds the cd, and turns what is repeated into variables. brash-save keeps the session as it was.",
                keys: &[("space", "take or leave a command"), ("v", "with or without variables"), ("t", "the last day"), ("Enter  c", "write it · copy it")],
                demo: &[Type("brash-script deploy.sh"), Run, Out("+ ● npm run build"), Out("~ ○ npm run biuld      failed"), Out("+ ● rsync -a dist/ \"$HOST\":www"), Key("Enter"), Out("~ written: deploy.sh")],
                example: "brash-script",
            },
            Page {
                title: "A record of what ran",
                text: "With audit_log = 1 each command is added to a file: when, who, where, how it went and how long it took.",
                keys: &[("audit_log = 1", "keep the record"), ("brash-log 20", "its last lines"), ("brash-log rsync", "those with that text")],
                demo: &[Type("brash-log rsync"), Run, Out(" 2026-12-20 18:02  ~/web  0  4s  rsync -a dist/ web:")],
                example: "brash-log",
            },
        ],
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

    // ── Git ─────────────────────────────────────────────────────────────────────────────
    Topic {
        name: "brash-git",
        group: GIT,
        about: "brash-git (Alt+G): stage, commit, branches, rebases, stashes, on a screen of its own.",
        pages: &[Page {
            title: "Git with one key",
            text: "brash-git, or Alt+G, shows what changed. Tab unfolds a file down to its lines, and one key stages, discards or commits what is under the cursor. ? shows all the keys.",
            keys: &[("Tab", "unfold, fold"), ("s  u  x", "stage · unstage · discard"), ("v", "choose lines"), ("c  b  r  z", "commit · branch · rebase · stash"), ("P  F", "push · pull")],
            demo: &[Key("Alt+G"), Out("* ▾ Changes 1"), Out("   ▸ modified  src/lib.rs  +2 -1"), Pause(600), Key("s"), Out("* ▾ Staged 1"), Out("   ▸ modified  src/lib.rs  +2 -1"), Pause(500), Key("c"), Key("c"), Out("~ write the message, Ctrl+S commits")],
            example: "brash-git",
        }],
    },
    Topic {
        name: "Who wrote it, and requests",
        group: GIT,
        about: "Who wrote each line, the history of a file, pull requests and issues.",
        pages: &[
            Page {
                title: "Who wrote it",
                text: "L on a file shows each line with its commit. Enter shows the commit, and , the file as it was before it, as many times as you want.",
                keys: &[("L  b", "who wrote each line"), ("L  h  l", "the history of the file · of those lines"), (",", "before that commit"), ("brash-git blame FILE:LINE", "from the line")],
                demo: &[Type("brash-git blame src/app.rs:42"), Run, Out("~ 3f2a91c  Ana    2 d   fn open() {"), Out("* 81bc04e  Luis   3 w       retry(3);"), Key("Enter"), Out(" Try again when the network is down")],
                example: "brash-git blame ",
            },
            Page {
                title: "Pull requests and issues",
                text: "H, with gh for GitHub or glab for GitLab: the list says how the checks and the review go. H on one comments, approves, merges or checks it out.",
                keys: &[("H", "the menu"), ("brash-git prs", "pull requests"), ("brash-git issues", "issues"), ("H  n", "push the branch and make a new one")],
                demo: &[Type("brash-git prs"), Run, Out("* #42  Faster start      + checks   approved"), Out("  #40  New icons         … checks   to review")],
                example: "brash-git prs",
            },
        ],
    },
    Topic {
        name: "More of brash-git",
        group: GIT,
        about: "Undo a discard, cherry-pick, bisect, conflicts, and any git command.",
        pages: &[
            Page {
                title: "What else it does",
                text: "? shows all the keys. In a menu, - and a letter turns an option on, as in magit.",
                keys: &[("Z", "bring back what was discarded"), ("m  A  V  X", "merge · cherry-pick · revert · reset"), ("C  o  B", "go on or abort · ours, theirs · bisect"), ("l  d  /", "log · differences · search"), ("!  $", "any git command · what git said")],
                demo: &[Key("Alt+G"), Key("l"), Out("* 3f2a91c  Faster start      Ana   2 d"), Out("  81bc04e  Try again         Luis  3 w"), Key("Enter"), Out("~ the commit, with its changes")],
                example: "brash-git log",
            },
        ],
    },
    Topic {
        name: "All your repositories",
        group: GIT,
        about: "brash-repos: which have something to commit, to push or to pull.",
        pages: &[
            Page {
                title: "First those that need you",
                text: "Each with its branch, what is not committed and what is not pushed or pulled.",
                keys: &[("Enter", "open it in brash-git"), ("c", "go there"), ("f", "fetch all of them"), ("p", "pull, if it is a fast forward"), ("repos = ~/code", "where to look")],
                demo: &[Type("brash-repos"), Run, Out("* ~/repos/api    main    ~3 ?1  ↑2"), Out("  ~/repos/web    fix-7   ↓1"), Out("~ ~/repos/docs   main")],
                example: "brash-repos",
            },
        ],
    },
    Topic {
        name: "The sky of commits",
        group: GIT,
        about: "brash-sky: the commits of all the branches as stars.",
        pages: &[
            Page {
                title: "Your repository at night",
                text: "Time goes from left to right and each branch has its color. A merge is ◆ and the head ★. Yours shine more.",
                keys: &[("← →", "along a branch"), ("↑ ↓", "to another"), ("m  b", "your next one · the next with a name"), ("Enter", "see it in brash-git")],
                demo: &[Type("brash-sky"), Run, Out("       ·    ✦ fix-7"), Out("  · ·  ✦  ·    ·  ◆   ·"), Out("*              ★ main")],
                example: "brash-sky",
            },
        ],
    },

    // ── AI agents ───────────────────────────────────────────────────────────────────────
    Topic {
        name: "Ask from the line",
        group: AI,
        about: "? and some words leave the command on the line; Alt+A says why it failed.",
        pages: &[
            Page {
                title: "A command from words",
                text: "A line that begins with ? asks the agent you have installed (claude, qwen, agy, codex, gemini, opencode2). The command is left on the line: you read it and press Enter.",
                keys: &[("? words", "the command that does it"), ("Esc", "stop waiting"), ("ai = auto", "who is asked; 0: nobody"), ("ai_confirm = 1", "see what is sent before it goes")],
                demo: &[Type("? the biggest files here"), Run, Out("~ claude is thinking · 2s"), Pause(700), Out(" The ten biggest, sorted by size"), Type("du -ah . | sort -rh | head")],
                example: "? the biggest files here",
            },
            Page {
                title: "Why did it fail?",
                text: "Alt+A explains the last output, and ? on a block that of any command. Passwords are taken out before anything is sent.",
                keys: &[("Alt+A  brash-why", "explain it"), ("Enter", "put what it proposes on the line"), ("Tab", "another proposal"), ("a", "ask something more")],
                demo: &[Type("npm start"), Run, Out("! ✗ EADDRINUSE :3000"), Key("Alt+A"), Out(" Another program has the port 3000."), Type("brash-ports 3000")],
                example: "brash-why",
            },
            Page {
                title: "In brash-git",
                text: "a reviews the changes with notes under each line, commits with a message in the style of your last ones, or explains a commit.",
                keys: &[("a  r", "review"), ("a  c", "commit with its message"), ("a  e", "explain the commit"), ("Ctrl+R", "in the box: write the message")],
                demo: &[Key("Alt+G"), Key("a"), Key("r"), Out("+ + let n = v.len() - 1;"), Out("! ▸ goes below zero if v is empty")],
                example: "brash-git",
            },
        ],
    },
    Topic {
        name: "The agents that are open",
        group: AI,
        about: "Alt+M: which work and which wait for you; what they changed, and taking it back.",
        pages: &[
            Page {
                title: "Who waits for you",
                text: "Alt+M lists the agents that are open. brash tells you when one waits for your answer or has ended, unless you have it in front. They are followed best inside tmux.",
                keys: &[("Alt+M  brash-agents", "the list"), ("?  ⏳  ✓", "waits · works · has ended"), ("Enter  t  x", "go to it · tell it something · end it"), ("agent_notify = 0", "do not tell me")],
                demo: &[Key("Alt+M"), Out("* ▌ claude  ? waits for you   84k  ~/repos/api"), Out("   qwen    ⏳ works        12k  ~/repos/web"), Pause(600), Key("Enter")],
                example: "brash-agents",
            },
            Page {
                title: "What it changed",
                text: "When an agent ends, brash says which files changed while it was open. brash-touched shows them and takes back what you do not want; what you had before stays.",
                keys: &[("brash-touched", "what it changed"), ("x", "take back a piece, or a file"), ("X", "take back all of it"), ("agent_changes = 0", "do not follow it")],
                demo: &[Type("claude"), Run, Out("~ claude changed 3 files: brash-touched"), Type("brash-touched"), Run, Out("* ~ src/api.rs   +40 -2"), Key("x"), Out("~ as it was")],
                example: "brash-touched",
            },
            Page {
                title: "Tell it something",
                text: "brash-tell writes the last output in the agent you have open in another pane of tmux, for you to add what you want and send it.",
                keys: &[("brash-tell why?", "the last output, with your words"), ("brash-tell diff", "your changes"), ("brash-tell FILE", "a file"), ("a", "on a block: that one")],
                demo: &[Type("cargo test"), Run, Out("! ✗ 1 failed"), Type("brash-tell fix this"), Run, Out("~ written in claude, pane 2")],
                example: "brash-tell",
            },
        ],
    },
    Topic {
        name: "Tasks and conversations",
        group: AI,
        about: "One task for several agents, to keep the best; any conversation, to go on with it.",
        pages: &[
            Page {
                title: "Several at once",
                text: "Each agent does the task in a copy of the repository of its own. You compare what they did and keep one.",
                keys: &[("brash-try A,B TASK", "give the task"), ("brash-try", "see how they go"), ("Enter", "what one did"), ("k", "bring it here, staged"), ("x", "delete it")],
                demo: &[Type("brash-try claude,qwen add a dark theme"), Run, Out("+ claude  ✓ 4 files   +120 -8"), Out("~ qwen    ⏳ 1m20s"), Key("k"), Out("~ staged here")],
                example: "brash-try",
            },
            Page {
                title: "The conversations",
                text: "brash-chats lists those that claude, qwen and codex keep, first those of this directory.",
                keys: &[("/", "find by title"), ("/ and Enter", "look inside them too"), ("Enter", "go on with it")],
                demo: &[Type("brash-chats"), Run, Out("* claude  2 h   The login that fails"), Out("  codex   3 d   Move to the new API")],
                example: "brash-chats",
            },
        ],
    },

    // ── tmux ────────────────────────────────────────────────────────────────────────────
    Topic {
        name: "The panes with brash",
        group: TMUX,
        about: "Alt+W: what each pane runs and how it went; bring its output, or type in it.",
        pages: &[
            Page {
                title: "What runs where",
                text: "Alt+W lists the panes of all the sessions that have brash, with the last lines of the one chosen.",
                keys: &[("Alt+W  brash-panes", "the list"), ("Enter", "go to it"), ("tmux_panes_all = 1", "those without brash too")],
                demo: &[Key("Alt+W"), Out("* ▸ work:2.1   ⏳ make test    40s"), Out("   work:3.1   ✓ git push      5m ago"), Out("   logs:1.1   ✗ ssh web-1     1h ago")],
                example: "brash-panes",
            },
            Page {
                title: "From pane to pane",
                text: "Type something in another pane, or bring what it printed as if it had been printed here. Tab lists the panes.",
                keys: &[("brash-send TARGET TEXT", "type it there, with Enter (-n: without)"), ("brash-send -o TARGET", "paste the last output there"), ("brash-grab TARGET", "bring its last output here"), ("| grep x", "and filter it, once it is here")],
                demo: &[Type("brash-grab work:2.1"), Run, Out(" test login … ok"), Out("! test logout … FAILED"), Type("| grep -c ok"), Run, Out(" 1")],
                example: "brash-grab ",
            },
        ],
    },
    Topic {
        name: "Run it beside",
        group: TMUX,
        about: "Alt+X runs the line in a pane beside, and tells here how it went.",
        pages: &[
            Page {
                title: "Go on with other things",
                text: "With your aliases, your variables and this directory. The pane closes if it went well and stays if it failed.",
                keys: &[("Alt+X", "the line, beside"), ("brash-beside CMD", "the same"), ("tmux_beside = right", "left, below, above, window"), ("tmux_beside_keep = failed", "always, never")],
                demo: &[Type("make test"), Key("Alt+X"), Pause(700), Out("~ beside: ⏳ make test"), Pause(900), Out("+ beside: ✓ make test · 12s")],
                example: "brash-beside ",
            },
        ],
    },
    Topic {
        name: "Windows",
        group: TMUX,
        about: "The windows of tmux on the bar, named after what they run.",
        pages: &[
            Page {
                title: "On the bar",
                text: "tmux_windows puts the windows of the session on the bar, with those that run something or have failed. A click or Alt and a number goes to one.",
                keys: &[("tmux_windows = under_center", "where they go; 0: nowhere"), ("Alt+3", "go to the window 3"), ("brash-win [-n NAME] [DIR]", "a new one here"), ("tmux_title  tmux_done", "the name of the window, and its ✓"), ("brash-config tmux", "all its settings")],
                demo: &[Out("~ 1 brash · 2 make ⏳ · 3 test ✗"), Key("Alt+3"), Out("* 1 brash · 2 make ⏳ · 3 test ✗"), Out("! ✗ 1 failed")],
                example: "brash-config tmux",
            },
        ],
    },

    // ── Look and settings ──────────────────────────────────────────────────────────────
    Topic { name: "Themes", group: LOOK, about: "Dozens of color themes, each previewed on your own bar.", pages: &[INTRO[11]] },
    Topic {
        name: "Make a theme",
        group: LOOK,
        about: "A theme from a photo, from one color or from a base16 scheme.",
        pages: &[
            Page {
                title: "From a photo",
                text: "The colors of a photo, made light or dark enough to be read over your background. You see it at once; brash-themes is where it is chosen to stay.",
                keys: &[("brash-themes from FILE", "from a photo"), ("brash-themes from \"#5f87ff\" blue", "from one color, with a name"), ("brash --import-base16 FILE", "from a base16 scheme"), ("*.theme", "in ~/.config/brash/themes, by hand")],
                demo: &[Type("brash-themes from beach.jpg"), Run, Out("+ ■ ■ ■ ■ ■  beach"), Out("~ brash-themes keeps it")],
                example: "brash-themes from ",
            },
        ],
    },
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
            Page {
                title: "Blocks of color",
                text: "bar_shape puts each part of what is around the bar in a block of its color, in the way of Powerline. Most shapes need a Nerd Font.",
                keys: &[("bar_shape = round", "arrow, slant, flame, fade, block"), ("bar_shape_fill = soft", "solid, gradient"), ("bar_shape_gap = 1", "set apart"), ("brash-config", "see each as you choose it")],
                demo: &[Out("* ~/brash  main  ±2 "), Pause(500), Out("~ [ ~/brash ] [ main ] [ ±2 ]")],
                example: "brash-config",
            },
            Page {
                title: "Small panes, other machines",
                text: "The bar can be smaller by itself in a narrow terminal, and have the lines in the warning color over ssh.",
                keys: &[("compact_below = 80", "columns; narrower than this, it shrinks"), ("compact_mode = simple", "minimal, empty"), ("ssh_border = 1", "the lines warn you over ssh")],
                demo: &[Type("ssh web-1"), Run, Out("! ───────────────────────────"), Out("! deploy@web-1 ❯")],
                example: "",
            },
        ],
    },
    Topic {
        name: "Borders, gradient, stripes",
        group: LOOK,
        about: "Rounded, double or thick borders, a gradient on the bar, stripes, icons and a bar at the side of each block.",
        pages: &[
            Page {
                title: "Small things that add up",
                text: "border, gradient, block_gap, indent_guides, zebra, icons and more in [style] change how things look. The bar glows and counts the time while a command runs, diffs and JSON are colored, and a long command flashes when it ends.",
                keys: &[("border = double", "rounded · double · thick"), ("gradient = \"#ff5f87, #5f87ff\"", "on the bar"), ("block_gap = rule", "a fine line between commands"), ("indent_guides = 1", "guides in the indentation"), ("zebra · icons", "stripes · icons in lists and history")],
                demo: &[Type("grep -n gradient brash.conf"), Run, Out(" 41: # gradient = \"#ff5f87, #5f87ff\""), Out(" 42: # border = rounded"), Out("~ each of them has its default in brash.conf")],
                example: "brash --dump-config",
            },
            Page {
                title: "A bar that breathes",
                text: "bar_mood makes the lines of the bar lean, very slowly, to how things are. It is off until you turn it on.",
                keys: &[("bar_mood = load", "yellow when the machine is busy"), ("bar_mood = hour", "cold at night, warm at sunrise"), ("bar_mood = result", "red for a while after a failure"), ("bar_mood = all", "the three of them")],
                demo: &[Type("cargo test"), Run, Out("! ✗ exit 101"), Out("! ─────────────────────"), Pause(900), Out("~ ─────────────────────")],
                example: "brash-config bar_mood",
            },
        ],
    },
    Topic {
        name: "A frame around it",
        group: LOOK,
        about: "A frame around the terminal, that shows the progress, a failure and what you write on it.",
        pages: &[
            Page {
                title: "Around the terminal",
                text: "It has the lines of border and the colors of gradient. It needs fixed_bar = 1. A program that takes the screen, like vim, has all of it.",
                keys: &[("frame = full", "lines: only above and below"), ("frame_progress = 1", "fills up with the command"), ("frame_state = 1", "red on a failure, and for root"), ("frame_below = 80", "none if it is narrower"), ("frame_tmux = 0", "none inside tmux")],
                demo: &[Out("  ╭─ ~/brash ───────────╮"), Out("  │ ❯ make              │"), Out("  ╰──────────── 12:30 ──╯"), Pause(700), Out("* ┏━━━━━━━━━━━━━━━━━━━━━┓"), Out("*   50%                 ┃")],
                example: "brash-config frame",
            },
            Page {
                title: "What is written on it",
                text: "Six places, three above and three below, with the same tokens as the prompts: the directory, the branch, the time, a segment of yours.",
                keys: &[("frame_top_left = \"\\w\"", "the directory"), ("frame_top_center", "in the middle"), ("frame_top_right", "at the right"), ("frame_bottom_left", "and _center, below"), ("frame_bottom_right = \"\\t\"", "the time")],
                demo: &[Out("  ╭─ ~/brash ─────── main ─╮"), Out("  │                        │"), Out("  ╰─ ana@web ───── 12:30 ──╯")],
                example: "brash-config frame_top_left",
            },
        ],
    },
    Topic {
        name: "Effects",
        group: LOOK,
        about: "Matrix, rain or fire when you do nothing, with a lock if you want; a glitch when something fails.",
        pages: &[
            Page {
                title: "When nothing happens",
                text: "After a while without a key, something fills the empty part of the screen. Any key ends it. idle_lock asks for your password. It is all off by default.",
                keys: &[("idle_fx = matrix", "binary, hex, rain, fire, all"), ("idle_after = 120", "seconds"), ("idle_color  idle_density", "how it looks"), ("idle_lock = 1", "ask for your password"), ("animations = 0", "no movement at all")],
                demo: &[Out("+ ｱ   7   ｹ     3    ﾂ"), Out("+   ﾈ   ﾘ   1    ｻ"), Out("~ 0    ｵ     ﾔ   8"), Key("any key"), Type("")],
                example: "brash-config",
            },
            Page {
                title: "When something happens",
                text: "A command that fails can glitch on the bar, and a light can run along it when you change directory. The logo has its entrance too.",
                keys: &[("error_glitch = 1", "on a failure"), ("cd_sweep = 1", "on a cd"), ("logo_fx = reveal", "scroll, lines, type, none"), ("banner = ~/logo.txt", "your own logo"), ("show_banner = 0", "none")],
                demo: &[Type("cd /etc"), Run, Out("* ━━━━━━━━━━━━━━──────"), Type("fales"), Run, Out("! f▒l░s"), Out("! ✗ exit 127")],
                example: "brash-config",
            },
        ],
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
    Topic {
        name: "Installing and updating",
        group: LOOK,
        about: "Start with brash in each terminal, keep it up to date, use it as your shell.",
        pages: &[
            Page {
                title: "Start with it",
                text: "brash wraps your own shell: with -c, a script or no terminal it steps aside and lets it work. If it cannot start, your shell does.",
                keys: &[("brash --autostart", "open it in each terminal"), ("brash --no-autostart", "no longer"), ("chsh -s $(command -v brash)", "as your login shell"), ("shell = zsh", "in [system]: which it wraps")],
                demo: &[Type("brash --autostart"), Run, Out(" bash: start brash in each terminal? [Y/n]"), Out("+ done")],
                example: "",
            },
            Page {
                title: "Keep it up to date",
                text: "Installed with install.sh it updates itself; from a package or cargo it only says that there is a new one.",
                keys: &[("brash-update", "what is new, and install it"), ("brash-version", "the one you have"), ("auto_upgrade = 0", "do not install by itself"), ("update_notice = 0", "do not even look")],
                demo: &[Type("brash-update"), Run, Out(" what is new…"), Out(" Update to the new version? [Y/n]")],
                example: "brash-version",
            },
        ],
    },
];
