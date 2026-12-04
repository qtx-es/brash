//! Startup banner: printed like the output of a first command.

use ratatui::{
    style::{Color, Style},
    text::{Line, Span},
};

use crate::config::Config;
use crate::prompt::{expand_banner, split_lines, GitInfo, PromptCtx, Role};
use crate::ui::{ansi_spans, role_style, strip_ansi};

/// Used when the config does not name a banner file.
const DEFAULT_BANNER: &str = include_str!("../logo");

/// Can we send color escapes? Not on `TERM=dumb`, with `NO_COLOR`, or when piped.
pub(crate) fn supports_ansi() -> bool {
    let term = std::env::var("TERM").unwrap_or_default();
    let tty = unsafe { libc::isatty(1) == 1 };
    tty && !term.is_empty() && term != "dumb" && std::env::var_os("NO_COLOR").is_none()
}

/// Recolor the logo's ANSI colors with shades of the theme's accent:
/// red (body) -> accent, dark gray (edges) -> darker, light red (highlights) -> lighter.
fn remap(style: Style, s: &crate::theme::Shades) -> Style {
    let map = |c: Color| match c {
        Color::Red => s.base,
        Color::LightRed => s.light,
        Color::DarkGray => s.dark,
        Color::White | Color::Gray => s.white,
        other => other,
    };
    Style { fg: style.fg.map(map), bg: style.bg.map(map), ..style }
}

/// Does `text` use one of these tokens (`\\g`, `\\S`...)? A `\\\\` is a backslash, not the start of one.
fn uses_any(text: &str, letters: &[char]) -> bool {
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some(n) if letters.contains(&n) => return true,
                _ => {}
            }
        }
    }
    false
}

/// Lines of `text` with prompt tokens expanded and colored by the theme. Colors the text
/// already has are kept (and recolored by `shades` for the built-in logo).
fn render(
    text: &str,
    ctx: &PromptCtx,
    ansi: bool,
    shades: Option<&crate::theme::Shades>,
) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    for src in text.lines() {
        for line in split_lines(&expand_banner(src, ctx)) {
            let mut st = Style::default();
            let mut spans: Vec<Span<'static>> = Vec::new();
            for seg in &line {
                let t = seg.text.replace('\u{a0}', " ");
                if !ansi {
                    spans.push(Span::raw(strip_ansi(&t)));
                } else if seg.role == Role::Plain {
                    let text_color = crate::theme::colors().by_key("text");
                    for mut sp in ansi_spans(&t, &mut st) {
                        if let Some(s) = shades {
                            sp.style = remap(sp.style, s);
                        }
                        // text the file did not color is the theme's text color
                        if matches!(sp.style.fg, None | Some(Color::Reset)) {
                            sp.style.fg = text_color.or(sp.style.fg);
                        }
                        spans.push(sp);
                    }
                } else {
                    spans.push(Span::styled(t, st.patch(role_style(seg.role))));
                }
            }
            out.push(Line::from(spans));
        }
    }
    out
}

/// The logo in red, whatever colors it had (the look of a start with configuration errors).
pub fn redden(lines: Vec<Line<'static>>) -> Vec<Line<'static>> {
    use ratatui::style::Color;
    lines
        .into_iter()
        .map(|l| {
            let spans: Vec<Span<'static>> = l
                .spans
                .into_iter()
                .map(|mut s| {
                    s.style.fg = Some(Color::Rgb(0xe5, 0x39, 0x35));
                    if s.style.bg.is_some_and(|c| c != Color::Reset) {
                        s.style.bg = Some(Color::Rgb(0xb7, 0x1c, 0x1c));
                    }
                    s
                })
                .collect();
            Line::from(spans)
        })
        .collect()
}

/// The logo's lines and the problems met on the way (printed below it, not mixed with it).
pub fn startup_lines(cfg: &Config, cwd: &str, branch: Option<&str>) -> (Vec<Line<'static>>, Vec<String>) {
    if !cfg.show_banner {
        return (Vec::new(), Vec::new());
    }
    let mut out: Vec<Line<'static>> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    // only the built-in logo follows the theme; a banner file keeps the colors it has
    let mut builtin = cfg.banner.is_none();
    let text = match &cfg.banner {
        Some(path) => match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => {
                warnings.push(format!("brash: cannot read the banner {}: {}; showing the built-in logo", path, e));
                builtin = true;
                DEFAULT_BANNER.to_string()
            }
        },
        None => DEFAULT_BANNER.to_string(),
    };

    // the repository can be slow to look at: only do it if the banner shows something from it
    let git = if uses_any(&text, &['g', 'G', 'b', 'S', 'C', 'U', 'Z', 'O', 'N', 'f', 'L', 'o']) {
        crate::git::gather(cwd)
    } else {
        GitInfo::default()
    };
    // the banner is printed once: give the public IP and the segments a moment to arrive
    if text.contains("\\I") {
        crate::net::wait_public_ip(std::time::Duration::from_millis(1500));
    }
    if text.contains("\\x{") {
        crate::segments::wait_all(std::time::Duration::from_millis(1500), cwd);
    }
    let ctx = PromptCtx { cwd, git_branch: branch, git_state: git.state, git, ..Default::default() };
    let shades = if builtin { crate::theme::logo_shades() } else { None };
    out.extend(render(&text, &ctx, supports_ansi(), shades.as_ref()));
    (out, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt::GitState;

    fn ctx() -> PromptCtx<'static> {
        PromptCtx { cwd: "/tmp", git_branch: Some("main"), git_state: GitState::Staged, ..Default::default() }
    }

    fn text(lines: &[Line]) -> Vec<String> {
        lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect()).collect()
    }

    #[test]
    fn tokens_are_expanded_and_colored_by_the_theme() {
        let th = crate::theme::colors();
        let l = render("on \\W [\\g]", &ctx(), true, None);
        assert_eq!(text(&l), vec!["on tmp [main]"]);
        let color = |needle: &str| l[0].spans.iter().find(|s| s.content.contains(needle)).unwrap().style.fg;
        assert_eq!(color("tmp"), th.role(Role::Dir));
        assert_eq!(color("main"), Some(th.git(GitState::Staged)));
        assert_eq!(color("on "), th.by_key("text")); // literal text has the theme's text color
    }

    #[test]
    fn existing_ansi_colors_survive_and_continue_across_tokens() {
        let l = render("\x1b[31mab\\Wcd\x1b[0mef", &ctx(), true, None);
        assert_eq!(text(&l), vec!["abtmpcdef"]);
        let sp = &l[0].spans;
        assert_eq!(sp[0].style.fg, Some(Color::Red));
        assert_eq!(sp[1].content, "tmp"); // the token takes the theme's color...
        assert_eq!(sp[1].style.fg, crate::theme::colors().role(Role::Dir));
        assert_eq!(sp[2].style.fg, Some(Color::Red)); // ...and the red run goes on after it
        assert_ne!(sp.last().unwrap().style.fg, Some(Color::Red)); // reset by \e[0m
    }

    #[test]
    fn ascii_art_is_left_alone() {
        // `$` runs, `$name`, `$(..)`, backticks and unknown `\x` are art, not code
        let art = "$$$$$M-  $HOME $(x) `y` \\q";
        assert_eq!(text(&render(art, &ctx(), true, None)), vec![art]);
        // but known tokens are tokens: `\_` is a real space
        assert_eq!(text(&render("/\\_/", &ctx(), true, None)), vec!["/ /"]);
    }

    #[test]
    fn braced_variables_and_escaped_backslashes() {
        std::env::set_var("BRASH_BANNER_TEST", "v");
        assert_eq!(text(&render("${BRASH_BANNER_TEST}|$BRASH_BANNER_TEST", &ctx(), true, None)), vec!["v|$BRASH_BANNER_TEST"]);
        assert_eq!(text(&render("a\\\\nb", &ctx(), true, None)), vec!["a\\nb"]);
    }

    #[test]
    fn tokens_are_inserted_and_never_eat_the_spaces_around_them() {
        // like typing with Insert off: what follows is pushed to the right, not overwritten
        let l = render("a  \\W  b", &ctx(), true, None);
        assert_eq!(text(&l), vec!["a  tmp  b"]);
        // a token that expands longer than its two characters lengthens the line
        assert_eq!(text(&render("|\\H|    |", &ctx(), true, None))[0].chars().count(), "|".len() + crate::prompt::plain(&crate::prompt::expand_prompt("\\H", &ctx())).chars().count() + "|    |".len());
        // columns after the token keep their spaces, in the line's own colors
        let c = render("\x1b[31mx \\u   y\x1b[0m", &ctx(), true, None);
        assert!(text(&c)[0].starts_with("x ") && text(&c)[0].ends_with("   y"));
        // empty expansions (no git branch) leave the surrounding spaces alone as well
        let none = PromptCtx { cwd: "/tmp", ..Default::default() };
        assert_eq!(text(&render("[ \\g ]", &none, true, None)), vec!["[  ]"]);
    }

    #[test]
    fn newline_token_splits_the_line() {
        assert_eq!(text(&render("one\\ntwo", &ctx(), true, None)), vec!["one", "two"]);
    }

    #[test]
    fn without_ansi_there_is_no_color_at_all() {
        let l = render("\x1b[31mab\x1b[0m \\W", &ctx(), false, None);
        assert_eq!(text(&l), vec!["ab tmp"]);
        assert!(l[0].spans.iter().all(|s| s.style == Style::default()));
    }

    #[test]
    fn the_builtin_logo_uses_a_token_and_it_gets_expanded() {
        // the logo carries tokens (the host name, the date...)
        assert!(DEFAULT_BANNER.contains('\\'));
        let l = render(DEFAULT_BANNER, &ctx(), true, None);
        assert_eq!(l.len(), DEFAULT_BANNER.lines().count());
        let all = text(&l).join("\n");
        assert!(!all.contains('\\'), "an unexpanded token is left: {all}");
    }
}
