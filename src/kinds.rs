//! What a program is for: `evince` opens PDFs, `mpv` plays videos, `vim` edits text. `Tab` offers the files
//! it is for first, then the directories (to go into), then the rest. Yours go in `[opens]`.

use std::sync::Mutex;

const IMAGES: &str = "png jpg jpeg gif webp bmp svg svgz tif tiff avif heic heif ico jxl";
const AUDIO: &str = "mp3 flac ogg oga opus wav m4a aac wma aiff ape mka mid midi";
const ARCHIVES: &str = "tar tgz gz bz2 tbz2 xz txz zst lz4 lzma zip jar war rar 7z deb rpm cpio ar";
const OFFICE: &str = "odt ods odp odg doc docx xls xlsx ppt pptx rtf csv tsv";
const BINARY: &str = "png jpg jpeg gif webp bmp tif tiff ico icns avif heic heif jxl svgz psd xcf raw cr2 cr3 nef arw dng orf raf rw2 pef srw pdf djvu epub mobi azw azw3 doc docx xls xlsx ppt pptx odt ods odp odg mp3 mp4 mkv avi mov webm flv wmv m4v mpg mpeg m2ts ogv 3gp vob flac ogg oga opus wav m4a aac wma aiff mka mid midi sf2 sf3 zip tar tgz gz bz2 tbz2 xz txz zst lz4 lzma 7z rar jar war apk cab cpio ar iso img qcow2 vmdk vdi vhd vhdx squashfs sqfs deb rpm msi dmg o a so ko dylib dll lib exe class pyc pyo whl egg gem rlib rmeta wasm beam dex elc bin dat db sqlite sqlite3 db3 parquet avro orc npy npz pkl pickle h5 hdf5 mo woff woff2 ttf otf ttc eot pfb swf";
const SOURCES: &str = "c h cc cpp cxx hpp hh m mm";

/// (programs, what they are for). A word with `!` before it is what they are not for: it goes last.
const TABLE: &[(&str, &str)] = &[
    // documents
    ("evince atril", "pdf ps eps djvu dvi xps cbz cbr tiff"),
    ("okular", "pdf epub djvu ps cbz cbr chm md"),
    ("zathura mupdf mutool", "pdf djvu ps cbz xps epub"),
    ("xpdf qpdfview pdftotext pdfinfo pdftoppm pdfimages pdfseparate pdfunite pdftocairo pdfdetach qpdf pdftk ocrmypdf pdfgrep pdftohtml pdfsig", "pdf"),
    ("gs gv ghostscript ps2pdf pdf2ps eps2pdf", "pdf ps eps"),
    ("calibre ebook-viewer ebook-convert ebook-meta foliate fbreader", "epub mobi azw azw3 fb2 pdf cbz lit"),
    ("libreoffice soffice abiword onlyoffice-desktopeditors wps", OFFICE),
    ("lowriter", "odt doc docx rtf txt"),
    ("localc gnumeric", "ods xls xlsx csv tsv"),
    ("loimpress", "odp ppt pptx"),
    ("pandoc", "md markdown rst docx odt html tex epub ipynb org txt adoc"),
    ("asciidoctor", "adoc asciidoc"),
    ("typst", "typ"),
    ("pdflatex xelatex lualatex latex latexmk tex pdftex", "tex ltx"),
    ("bibtex", "aux"),
    ("biber", "bcf"),
    ("lilypond", "ly"),
    ("musescore mscore", "mscz mscx mxl musicxml mid"),
    ("man", "1 2 3 4 5 6 7 8 man"),
    // images
    ("eog eom feh sxiv nsxiv imv gwenview ristretto viewnior geeqie qimgv gpicview pqiv swayimg mirage display shotwell xviewer nomacs", IMAGES),
    ("chafa viu timg catimg jp2a", "png jpg jpeg gif webp bmp tif tiff avif"),
    ("convert magick identify mogrify composite montage compare jpegoptim optipng pngquant cwebp dwebp exiftool jhead jpegtran oxipng cjpeg djpeg cavif gm", "png jpg jpeg gif webp bmp tif tiff avif heic svg"),
    ("gimp", "png jpg jpeg gif webp bmp tif tiff xcf psd svg ico"),
    ("krita", "kra png jpg jpeg psd ora xcf"),
    ("inkscape", "svg svgz pdf eps ai png"),
    ("darktable rawtherapee digikam", "cr2 cr3 nef arw dng orf raf rw2 pef srw jpg jpeg tif tiff"),
    ("rsvg-convert", "svg svgz"),
    // video and audio
    ("mpv vlc mplayer smplayer celluloid totem parole haruna", "mp4 mkv avi mov webm flv wmv m4v mpg mpeg ts m2ts ogv 3gp vob mp3 flac ogg oga opus wav m4a aac wma"),
    ("ffplay ffmpeg ffprobe mediainfo HandBrakeCLI handbrake kdenlive shotcut openshot melt youtube-dl-merge", "mp4 mkv avi mov webm flv wmv m4v mpg mpeg ts m2ts ogv 3gp vob mp3 flac ogg wav m4a aac"),
    ("mkvmerge mkvinfo mkvextract mkvpropedit mkvtoolnix-gui", "mkv mka mks mp4 webm srt ass"),
    ("aegisub subtitleeditor", "srt ass ssa sub vtt"),
    ("mpg123 mpg321 lame madplay", "mp3"),
    ("ogg123 oggenc vorbiscomment", "ogg oga"),
    ("flac metaflac", "flac wav"),
    ("opusenc opusdec opusinfo", "opus wav flac"),
    ("aplay paplay pw-play", "wav flac ogg mp3"),
    ("sox soxi play audacity ardour deadbeef rhythmbox clementine strawberry audacious qmmp mocp cmus id3v2 eyeD3 mid3v2 cdparanoia", AUDIO),
    ("timidity fluidsynth", "mid midi sf2 sf3"),
    // archives and packages
    ("tar bsdtar", "tar tgz gz bz2 tbz2 xz txz zst lzma"),
    ("unzip zipinfo zipgrep", "zip jar war apk epub docx xlsx pptx odt ods odp"),
    ("unrar rar", "rar"),
    ("7z 7za 7zr 7zz p7zip", "7z zip rar tar gz xz bz2 zst iso"),
    ("unar lsar atool aunpack file-roller ark engrampa xarchiver", ARCHIVES),
    ("gunzip gzip zcat zless zgrep", "gz tgz"),
    ("bunzip2 bzip2 bzcat bzless", "bz2 tbz2"),
    ("unxz xz xzcat xzless lzma unlzma", "xz txz lzma"),
    ("zstd unzstd zstdcat", "zst"),
    ("lz4 unlz4 lz4cat", "lz4"),
    ("dpkg dpkg-deb gdebi alien", "deb"),
    ("rpm rpm2cpio", "rpm"),
    ("cpio", "cpio"),
    ("unsquashfs mksquashfs", "squashfs sqfs"),
    ("flatpak", "flatpakref flatpakrepo flatpak"),
    // web and data
    ("firefox chromium chromium-browser google-chrome google-chrome-stable brave brave-browser vivaldi qutebrowser epiphany w3m lynx links elinks falkon librewolf", "html htm xhtml pdf svg png jpg gif webp"),
    ("jq gojq jless fx jaq", "json jsonl ndjson geojson"),
    ("yq", "yaml yml json toml xml"),
    ("yamllint ansible-playbook ansible-lint ansible-vault", "yml yaml"),
    ("xmllint xmlstarlet xsltproc", "xml xsl xslt html svg xhtml"),
    ("csvlook csvcut csvstat csvsql csvjson csvtool in2csv xsv mlr miller visidata vd qsv", "csv tsv json xlsx xls"),
    ("sqlite3 sqlitebrowser litecli", "db sqlite sqlite3 db3"),
    ("protoc", "proto"),
    ("jupyter jupytext papermill nbconvert", "ipynb"),
    ("openssl keytool", "pem crt cer key csr der p12 pfx jks"),
    ("gpg gpg2", "gpg asc sig pgp sign"),
    ("transmission-cli transmission-remote transmission-show rtorrent aria2c qbittorrent deluge ctorrent", "torrent"),
    ("fc-scan fontforge otfinfo ttx fonttools", "ttf otf woff woff2 ttc pfb"),
    // machine images
    ("qemu-img qemu-system-x86_64 qemu-system-aarch64 VBoxManage virt-install", "qcow2 qcow img raw vmdk vdi iso vhd vhdx"),
    ("isoinfo xorriso genisoimage mkisofs", "iso"),
    ("wine", "exe msi bat"),
    // 3D and maps
    ("blender", "blend obj fbx stl dae glb gltf ply"),
    ("freecad", "FCStd step stp iges igs stl"),
    ("openscad", "scad stl dxf"),
    ("meshlab cura prusa-slicer slic3r", "stl obj ply 3mf step off"),
    ("qgis", "qgz qgs shp gpkg geojson tif kml"),
    ("ogrinfo ogr2ogr gdalinfo gdal_translate gdalwarp", "shp gpkg geojson kml tif tiff vrt"),
    ("gpsbabel", "gpx kml tcx fit loc"),
    // programming languages
    ("python python3 pypy pypy3 ipython", "py pyw"),
    ("black flake8 ruff pylint mypy pytest isort autopep8 pyright pycodestyle bandit", "py pyi"),
    ("node nodejs", "js mjs cjs"),
    ("deno bun tsx ts-node tsc", "ts tsx js mjs jsx"),
    ("eslint prettier", "js jsx ts tsx mjs cjs json css scss md html vue"),
    ("stylelint", "css scss less sass"),
    ("ruby irb rubocop", "rb"),
    ("perl", "pl pm t"),
    ("php", "php"),
    ("lua luajit", "lua"),
    ("Rscript R", "R r Rmd"),
    ("julia", "jl"),
    ("elixir iex mix", "ex exs"),
    ("ghc runghc runhaskell ghci", "hs lhs"),
    ("ocaml ocamlfind dune", "ml mli"),
    ("rustc rustfmt", "rs"),
    ("gofmt go-vet", "go"),
    ("java", "jar class java"),
    ("javac", "java"),
    ("kotlinc kotlin", "kt kts"),
    ("scalac scala", "scala sc"),
    ("swift swiftc", "swift"),
    ("dart", "dart"),
    ("crystal", "cr"),
    ("nim", "nim"),
    ("zig", "zig"),
    ("gcc g++ cc c++ clang clang++ tcc", "c cc cpp cxx h hpp hh o s S"),
    ("clang-format clang-tidy cppcheck", SOURCES),
    ("gfortran", "f f90 f95 f03 for"),
    ("nasm yasm", "asm s nasm"),
    ("as ld", "s S o"),
    ("objdump readelf nm ldd strip size strings objcopy gdb lldb valgrind", "o a so out elf ko"),
    ("bash sh zsh dash ksh fish source", "sh bash zsh ksh"),
    ("shellcheck shfmt", "sh bash zsh ksh"),
    ("markdownlint glow mdcat grip mdless", "md markdown"),
    ("terraform-docs tflint", "tf tfvars"),
    ("patch diffstat colordiff filterdiff", "patch diff"),
    ("rustup-init", "sh"),
    // text: what is not text goes last
    ("vim nvim vi view nano micro emacs code codium subl sublime_text kate gedit mousepad pluma xed geany hx helix kak joe ne less more bat cat head tail wc grep egrep fgrep rg ag ack sed awk gawk nl tac fold diff comm sort uniq tee", ""),
];

/// What a program is for: the extensions that go first, and those that go last.
#[derive(Debug, Default, PartialEq, Clone)]
pub struct Kind {
    pub first: Vec<String>,
    pub last: Vec<String>,
}

static USER: Mutex<Vec<(String, Kind)>> = Mutex::new(Vec::new());

/// `[opens]`: `evince = "pdf djvu !png"`. They take the place of the built-in ones of that program.
pub fn set_user(list: Vec<(String, Kind)>) {
    *USER.lock().unwrap_or_else(|e| e.into_inner()) = list;
}

pub fn parse(value: &str) -> Kind {
    let mut kind = Kind::default();
    for word in value.split(|c: char| c == ',' || c.is_whitespace()).filter(|w| !w.is_empty()) {
        let word = word.trim_start_matches("*.").trim_start_matches('.');
        match word.strip_prefix('!') {
            Some(w) => kind.last.push(w.trim_start_matches('.').to_string()),
            None => kind.first.push(word.to_string()),
        }
    }
    kind
}

/// What `program` is for, if it is known. Text editors and viewers have the files that are not text last.
pub fn for_program(program: &str) -> Option<Kind> {
    let program = program.rsplit('/').next().unwrap_or(program);
    if let Some((_, kind)) = USER.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(p, _)| p == program) {
        return Some(kind.clone());
    }
    let (_, kinds) = TABLE.iter().find(|(names, _)| names.split_whitespace().any(|n| n == program))?;
    let list = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
    Some(if kinds.is_empty() { Kind { first: Vec::new(), last: list(BINARY) } } else { Kind { first: list(kinds), last: Vec::new() } })
}

/// The program that a line is about: the first word, past `sudo`, `env`, `time`, `nohup`, `xdg-` and `VAR=value`.
pub fn program_of(words: &[&str]) -> Option<String> {
    words.iter().find(|w| !w.contains('=') && !w.starts_with('-') && !matches!(**w, "sudo" | "doas" | "env" | "time" | "nohup" | "exec" | "command" | "nice" | "setsid")).map(|w| w.to_string())
}

/// What the line `words` is for: the program it runs, following aliases (`alias e=emacs`: `e` is for what `emacs` is for).
pub fn kind_of(words: &[&str]) -> Option<Kind> {
    let mut program = program_of(words)?;
    for _ in 0..5 {
        if let Some(kind) = for_program(&program) {
            return Some(kind);
        }
        let body = crate::executor::alias_command(&program)?;
        let inner: Vec<&str> = body.split_whitespace().collect();
        program = program_of(&inner)?;
    }
    None
}

/// Commands that only take directories: `Tab` offers no files after them.
const DIRECTORIES_ONLY: &[&str] = &["cd", "pushd", "rmdir", "chdir", "chroot"];

/// Does the line `words` run something that only takes directories (`cd`, or an alias of it)?
pub fn only_directories(words: &[&str]) -> bool {
    let Some(mut program) = program_of(words) else { return false };
    for _ in 0..5 {
        let name = program.rsplit('/').next().unwrap_or(&program);
        if DIRECTORIES_ONLY.contains(&name) {
            return true;
        }
        let Some(body) = crate::executor::alias_command(&program) else { return false };
        let inner: Vec<&str> = body.split_whitespace().collect();
        let Some(next) = program_of(&inner) else { return false };
        program = next;
    }
    false
}

/// `found` in the order that suits the program in `before` (what was typed ahead of the word), if it is known.
/// Run after the order by use: what a program is for goes ahead of what you used with it.
pub fn arrange(found: &mut [String], before: &str, cwd: &str) {
    let words: Vec<&str> = before.split_whitespace().collect();
    if let Some(kind) = kind_of(&words) {
        sort(found, &kind, &|w| std::path::Path::new(cwd).join(w).is_dir());
    }
}

fn extension(name: &str) -> String {
    let name = name.trim_end_matches('/');
    // `a.tar.gz` is a gz; a name that begins with a dot has no extension of its own
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => ext.to_string(),
        _ => String::new(),
    }
}

/// `names` (files, and directories ending in `/`) in the order that suits `kind`: the files it is for, then
/// the directories, then the rest; those it is not for go last. Each group keeps its order.
pub fn sort(names: &mut [String], kind: &Kind, is_dir: &dyn Fn(&str) -> bool) {
    let rank = |name: &str| -> u8 {
        let ext = extension(name).to_lowercase();
        let is_dir = name.ends_with('/') || is_dir(name);
        if is_dir {
            return 1;
        }
        if kind.last.iter().any(|e| e.eq_ignore_ascii_case(&ext)) {
            return 3;
        }
        if kind.first.iter().any(|e| e.eq_ignore_ascii_case(&ext)) {
            return 0;
        }
        2
    };
    names.sort_by_key(|n| rank(n));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(of: &[&str]) -> Vec<String> {
        of.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_viewer_has_its_files_first_then_directories() {
        let kind = for_program("evince").unwrap();
        let mut list = names(&["a.txt", "docs/", "b.PDF", "c.png", "d.pdf"]);
        sort(&mut list, &kind, &|_| false);
        assert_eq!(list, ["b.PDF", "d.pdf", "docs/", "a.txt", "c.png"]);
        assert!(for_program("/usr/bin/mpv").unwrap().first.contains(&"mkv".to_string()));
        assert!(for_program("nothing-known").is_none());
    }

    #[test]
    fn an_editor_has_what_is_not_text_last() {
        let kind = for_program("vim").unwrap();
        let mut list = names(&["a.png", "src/", "b.rs", "c.zip", "d.md"]);
        sort(&mut list, &kind, &|_| false);
        assert_eq!(list, ["src/", "b.rs", "d.md", "a.png", "c.zip"]);
        let mut list = names(&["x.parquet", "m.c", "k.cc", "p.py", "q.xyz", "d/"]);
        sort(&mut list, &kind, &|_| false);
        assert_eq!(list, ["d/", "m.c", "k.cc", "p.py", "q.xyz", "x.parquet"]);
    }

    #[test]
    fn the_program_is_found_past_sudo_and_variables() {
        assert_eq!(program_of(&["sudo", "-E", "vim"]).as_deref(), Some("vim"));
        assert_eq!(program_of(&["env", "A=1", "mpv", "x"]).as_deref(), Some("mpv"));
        assert_eq!(program_of(&["time", "evince"]).as_deref(), Some("evince"));
    }

    #[test]
    fn yours_win_and_a_bang_sends_to_the_end() {
        set_user(vec![("mupdf".into(), parse("djvu, .epub !pdf"))]);
        let kind = for_program("mupdf").unwrap();
        assert_eq!((kind.first.clone(), kind.last.clone()), (vec!["djvu".to_string(), "epub".to_string()], vec!["pdf".to_string()]));
        let mut list = names(&["a.pdf", "b.djvu", "c.txt"]);
        sort(&mut list, &kind, &|_| false);
        assert_eq!(list, ["b.djvu", "c.txt", "a.pdf"]);
        set_user(Vec::new());
    }

    #[test]
    fn a_program_is_in_one_row_only() {
        let mut seen = std::collections::HashSet::new();
        for (names, _) in TABLE {
            for n in names.split_whitespace() {
                assert!(seen.insert(n), "{n} is in two rows");
            }
        }
        assert!(seen.len() > 300, "{}", seen.len());
    }

    #[test]
    fn tab_puts_what_the_program_is_for_first() {
        let d = std::env::temp_dir().join(format!("brash-kinds-{}", std::process::id()));
        std::fs::create_dir_all(d.join("docs")).unwrap();
        for f in ["a.txt", "b.pdf", "c.png", "z.PDF"] {
            std::fs::write(d.join(f), "").unwrap();
        }
        let of = |line: &str| {
            let chars: Vec<char> = line.chars().collect();
            crate::completion::complete_with(&chars, chars.len(), &d.to_string_lossy(), false)
        };
        assert_eq!(of("evince "), ["b.pdf", "z.PDF", "docs/", "a.txt", "c.png"]);
        assert_eq!(of("sudo evince "), ["b.pdf", "z.PDF", "docs/", "a.txt", "c.png"]);
        // a text editor: what is not text goes last
        assert_eq!(of("vim "), ["docs/", "a.txt", "b.pdf", "c.png", "z.PDF"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn cd_is_offered_directories_only() {
        let d = std::env::temp_dir().join(format!("brash-cd-{}", std::process::id()));
        std::fs::create_dir_all(d.join("docs")).unwrap();
        std::fs::write(d.join("docs.txt"), "").unwrap();
        let of = |line: &str| {
            let chars: Vec<char> = line.chars().collect();
            crate::completion::complete_with(&chars, chars.len(), &d.to_string_lossy(), false)
        };
        assert_eq!(of("cd d"), ["docs/"]);
        assert_eq!(of("sudo rmdir d"), ["docs/"]);
        assert_eq!(of("ls d"), ["docs.txt", "docs/"]);
        assert!(only_directories(&["pushd"]) && !only_directories(&["ls"]));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_extension_of_a_name() {
        assert_eq!(extension("a.tar.gz"), "gz");
        assert_eq!(extension(".bashrc"), "");
        assert_eq!(extension("dir.d/"), "d");
        assert_eq!(extension("Makefile"), "");
    }
}
