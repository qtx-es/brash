use super::*;
use std::io::Write;

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("brash-peek-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }

    fn put(&self, name: &str, what: impl AsRef<[u8]>) -> &Dir {
        std::fs::create_dir_all(self.0.join(name).parent().unwrap()).unwrap();
        std::fs::write(self.0.join(name), what).unwrap();
        self
    }

    fn found(&self, name: &str, change: impl Fn(&mut Ask)) -> Result<Option<Found>, String> {
        let path = self.0.join(name);
        let mut ask = Ask { path: &path, cols: 60, rows: 10, full: false, kinds: u16::MAX, secrets: false, sharp: false, pictures: true, pixels: (600, 280), stop: &|| false };
        change(&mut ask);
        look(&ask)
    }

    fn said(&self, name: &str) -> (String, String) {
        self.with(name, |_| {})
    }

    fn with(&self, name: &str, change: impl Fn(&mut Ask)) -> (String, String) {
        match self.found(name, change) {
            Ok(Some(f)) => (f.lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>().trim_end().to_string()).collect::<Vec<_>>().join("\n"), f.about),
            Ok(None) => (String::new(), "nothing".into()),
            Err(e) => (String::new(), e),
        }
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn text_is_shown_without_what_a_terminal_would_obey() {
    let d = Dir::new("text");
    d.put("a.rs", "\n\n// hello\nfn main() {\n\tlet s = \"x\";\n}\n").put("evil", "a\x1b]0;x\x07b\u{202e}c\nend");
    let (t, about) = d.said("a.rs");
    assert_eq!((t.as_str(), about.as_str()), ("// hello\nfn main() {\n    let s = \"x\";\n}", "Rust · 6 lines · 39 B"));
    assert_eq!(d.said("evil").0, "a·]0;x·b·c\nend");
    // as wide as the box, whatever it is
    d.put("wide", "é".repeat(5000));
    assert_eq!(width(&d.said("wide").0), 60);
    d.put("none", "");
    assert_eq!(d.said("none").0, "empty");
    assert_eq!(d.said("nowhere").1, "it is not there");
    // (Latin-1, and UTF-16)
    d.put("latin", b"a\xf1o").put("wide16", b"\xff\xfeh\0i\0");
    assert_eq!((d.said("latin").0.as_str(), d.said("wide16").0.as_str()), ("año", "hi"));
    assert_eq!(d.with("a.rs", |a| a.kinds = Kind::Dir.bit()).1, "nothing");
}

#[test]
fn passwords_are_not_shown() {
    let d = Dir::new("secrets");
    d.put(".env", "# x\nDB=hunter2\nKEY=abc\n").put(".env.example", "DB=here\n").put("app.toml", "password = \"hunter2hunter2\"\nport = 1\n").put("prod.tfvars", "a = 1").put("x.json", "{\"password\": \"hunter2hunter2\", \"port\": 1}");
    let (t, _) = d.said(".env");
    assert!(t.contains("not shown") && t.contains("2 values") && !t.contains("hunter2"), "{t}");
    assert!(d.with(".env", |a| a.secrets = true).0.contains("DB=hunter2"));
    assert!(d.said(".env.example").0.contains("here"));
    assert!(d.said("prod.tfvars").0.contains("not shown"));
    for f in ["app.toml", "x.json"] {
        let (t, _) = d.said(f);
        assert!(!t.contains("hunter2") && t.contains("port"), "{t}");
    }
}

#[test]
fn a_folder_says_what_is_in_it() {
    let d = Dir::new("folder");
    d.put("f/src/a.rs", "12345").put("f/b.txt", "1").put("f/.hidden", "").put("f/.git/HEAD", "ref: refs/heads/topic\n");
    let (t, about) = d.said("f");
    assert!(t.starts_with("git topic\nsrc/"), "{t}");
    assert!(t.contains("b.txt\n.hidden"), "{t}");
    assert_eq!(about, "2 folders · 2 files · 4 in all · 28 B");
    for i in 0..500 {
        d.put(&format!("many/file{i:03}"), "");
    }
    let (t, _) = d.said("many");
    assert_eq!(t.lines().count(), 10);
    assert!(t.starts_with("file000  file009") && t.lines().last().unwrap().starts_with("… "), "{t}");
    std::fs::create_dir(d.0.join("no")).unwrap();
    assert_eq!(d.said("no").0, "empty");
}

fn tar_of(files: &[(&str, &str)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, text) in files {
        let mut h = [0u8; 512];
        h[..name.len()].copy_from_slice(name.as_bytes());
        h[124..135].copy_from_slice(format!("{:011o}", text.len()).as_bytes());
        h[156] = if name.ends_with('/') { b'5' } else { b'0' };
        h[257..263].copy_from_slice(b"ustar\0");
        out.extend(h);
        out.extend(text.as_bytes());
        out.resize(out.len().div_ceil(512) * 512, 0);
    }
    out.resize(out.len() + 1024, 0);
    out
}

fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
    let (mut out, mut list) = (Vec::new(), Vec::new());
    for (name, text) in files {
        let at = out.len() as u32;
        let mut own = [0u8; 46];
        own[..4].copy_from_slice(b"PK\x01\x02");
        own[24..28].copy_from_slice(&(text.len() as u32).to_le_bytes());
        own[28..30].copy_from_slice(&(name.len() as u16).to_le_bytes());
        own[42..46].copy_from_slice(&at.to_le_bytes());
        list.extend(own);
        list.extend(name.as_bytes());
        out.extend(b"PK\x03\x04");
        out.extend([0; 26]);
        out.extend(name.as_bytes());
        out.extend(text.as_bytes());
    }
    let at = out.len() as u32;
    out.extend(&list);
    let mut end = [0u8; 22];
    end[..4].copy_from_slice(b"PK\x05\x06");
    end[10..12].copy_from_slice(&(files.len() as u16).to_le_bytes());
    end[12..16].copy_from_slice(&(list.len() as u32).to_le_bytes());
    end[16..20].copy_from_slice(&at.to_le_bytes());
    out.extend(end);
    out
}

#[test]
fn an_archive_says_what_it_would_leave_behind() {
    let d = Dir::new("archive");
    let good = [("app-1/", ""), ("app-1/README", "hello"), ("app-1/src/main.rs", "fn main() {}")];
    let loose = [("a", "1"), ("b", "2"), ("c/d", "3")];
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(&tar_of(&good)).unwrap();
    d.put("a.tar", tar_of(&good)).put("a.tgz", gz.finish().unwrap()).put("a.zip", zip_of(&good)).put("b.zip", zip_of(&loose)).put("bad.zip", zip_of(&[("../x", "1")])).put("no.zip", b"PK\x03\x04rubbish");
    for f in ["a.tar", "a.tgz", "a.zip"] {
        let (t, about) = d.said(f);
        assert!(t.starts_with("✓ all of it in app-1/") && t.contains("app-1/src/main.rs") && about.contains("2 files · 17 B"), "{f}: {t} {about}");
    }
    assert!(d.said("b.zip").0.starts_with("⚠ 3 loose things"), "{:?}", d.said("b.zip"));
    assert!(d.said("bad.zip").0.contains("leave the folder"));
    assert!(d.said("no.zip").1.contains("cannot be read"));
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(b"one\ntwo\n").unwrap();
    d.put("x.txt.gz", gz.finish().unwrap());
    assert_eq!(d.said("x.txt.gz").0, "one\ntwo");
}

#[test]
fn tables_and_data() {
    let d = Dir::new("data");
    d.put("t.csv", "name,age\n\"Ana, B\",30\nLuis,7\n");
    let (t, about) = d.said("t.csv");
    assert_eq!(t, "name    age\n───────────\nAna, B   30\nLuis      7");
    assert_eq!(about, "2 rows · 2 columns · 28 B");
    d.put("package.json", format!("{{\"name\":\"x\",\"deps\":{{{}}},\"scripts\":{{\"build\":\"tsc\",\"test\":\"jest\"}}}}", (0..20).map(|i| format!("\"d{i}\":1")).collect::<Vec<_>>().join(",")));
    let (t, about) = d.said("package.json");
    assert_eq!(t, "name: \"x\"\ndeps: {20}\nscripts: {2}\n  build: \"tsc\"\n  test: \"jest\"");
    assert!(about.starts_with("JSON · 3 keys"));
    d.put("c.yaml", format!("# x\nservices:\n  web:\n    image: a\n{}volumes: 1\n", "    p: 1\n".repeat(20)));
    assert_eq!(d.said("c.yaml").0, format!("services:\n  web:\n    image: a\n{}volumes: 1", "    p: 1\n".repeat(6)));
    d.put("broken.json", "{\"a\": ");
    assert!(d.said("broken.json").0.contains("\"a\""));
}

#[test]
fn markdown_and_logs() {
    let d = Dir::new("markdown");
    d.put("r.md", "---\nx: 1\n---\n# Title\n\nSome **bold** <b>and</b>\n`code` [here](http://x).\n\n- one\n  more\n- [x] two\n\n```sh\nls # x\n```\n<br>\n");
    let (t, about) = d.said("r.md");
    assert_eq!(t, "Title\n─────\n\nSome bold and code here.\n\n• one more\n☑ two\n\n▏ ls # x");
    assert!(about.starts_with("Markdown · "), "{about}");
    let lines: String = (0..100).map(|i| format!("{} line {i}\n", if i % 40 == 0 { "ERROR" } else { "INFO" })).collect();
    d.put("a.log", lines);
    let (t, about) = d.said("a.log");
    assert!(t.starts_with("INFO line 90") && t.ends_with("line 99"));
    assert!(about.starts_with("100 lines · 3 errors · "), "{about}");
}

#[test]
fn programs_and_bytes() {
    let d = Dir::new("binary");
    // this very program
    if cfg!(target_os = "linux") {
        std::os::unix::fs::symlink(std::env::current_exe().unwrap(), d.0.join("me")).unwrap();
        let (t, about) = d.with("me", |a| a.cols = 100);
        assert!(about.starts_with("ELF program · "), "{about}");
        assert!(t.contains("linked"), "{t}");
    }
    d.put("x.bin", b"AB\0\x01rest\xff");
    let (t, _) = d.said("x.bin");
    assert_eq!(t, "000000  41 42 00 01 72 65 73 74  AB··rest\n000008  ff                       ·");
    // cut anywhere, it is only bytes
    let me = std::fs::read(std::env::current_exe().unwrap()).unwrap();
    for n in [5, 20, 60, 64, 1000, 5000] {
        d.put("cut", &me[..n]);
        d.said("cut");
    }
}

/// A certificate of example.org until 2030-01-02, and a key: made with openssl for this test.
const CERT: &str = include_str!("../../tests/data/cert.pem");

#[test]
fn certificates_and_keys() {
    let d = Dir::new("certs");
    d.put("c.pem", CERT);
    let (t, about) = d.said("c.pem");
    assert!(t.starts_with("example.org (Example)\nuntil     2030-01-02"), "{t}");
    assert!(t.contains("given by  itself") && t.contains("EC P-256") && t.contains("also for  www.example.org, 10.0.0.1"), "{t}");
    assert!(about.starts_with("certificate · "));
    // whatever its name is, what is in a private key is never shown
    let edge = "PRIVATE KEY-----";
    d.put("id_x", format!("-----BEGIN {edge}\nQUJDREVG\n-----END {edge}\n"));
    let (t, about) = d.with("id_x", |a| a.secrets = true);
    assert!(t.contains("private key") && t.contains("without a password") && !t.contains("QUJD"), "{t}");
    assert!(about.starts_with("private key"));
    let der = crate::decode::base64(&CERT.lines().filter(|l| !l.starts_with('-')).collect::<String>()).unwrap();
    for n in [2, 10, 50, 200, der.len()] {
        d.put("cut.der", &der[..n]);
        d.said("cut.der");
    }
    assert!(d.said("cut.der").0.contains("example.org"));
}

#[test]
fn a_song_says_its_name_and_shows_its_cover() {
    let d = Dir::new("audio");
    let mut png = Vec::new();
    DynamicImage::new_rgb8(4, 4).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    d.put("s.mp3", media::tests::song(&png, 383));
    let (t, about) = d.said("s.mp3");
    assert_eq!(t, "Blue sky\nAna\nDays · 2021");
    assert!(about.starts_with("MP3 · 0:10 · "), "{about}");
    assert_eq!(d.found("s.mp3", |_| {}).unwrap().unwrap().image.unwrap().width(), 4);
    let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data".to_vec();
    wav.extend(16000u32.to_le_bytes());
    wav.extend([0; 16000]);
    d.put("s.wav", wav);
    assert!(d.said("s.wav").1.starts_with("WAV · 0:02 · "), "{:?}", d.said("s.wav"));
}

#[test]
fn what_is_broken_is_only_broken() {
    let d = Dir::new("broken");
    for (n, h) in [("a.mp3", &b"ID3\x03\0\0\x7f\x7f\x7f\x7fTIT2\xff\xff\xff\xff"[..]), ("a.flac", b"fLaC\x84\xff\xff\xff\0"), ("a.ogg", b"OggS\0\0\x03vorbis\xff\xff\xff\xff\0\0"), ("a.m4a", b"\0\0\0\x08ftyp\0\0\0\x01moov"), ("a.ttf", b"\0\x01\0\0\xff\xff"), ("a.pdf", b"%PDF-1"), ("a.svg", b"<svg"), ("a.wav", b"RIFF\0\0\0\0WAVEfmt \xff\xff\xff\xff"), ("a.exe", b"MZ\0\0"), ("a.tar.xz", b"\xfd7zXZ\0rubbish")] {
        d.put(n, h);
        let _ = d.found(n, |_| {});
    }
}

#[test]
fn the_names_of_the_kinds() {
    assert_eq!(parse_kinds("dirs, text").map(kinds_text), Ok("text dirs".into()));
    assert_eq!(parse_kinds("all").map(kinds_text), Ok("all".into()));
    assert_eq!(parse_kinds("0"), Ok(0));
    assert!(parse_kinds("films").is_err());
}
