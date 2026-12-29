//! The options of `[style]` that came after the bar and the prompts: the sums on the line, what a command would
//! touch, the pictures, the shapes of the bar, the git panel... All of them are read, written and shown in
//! `brash-config` from here.

/// Where what a command would touch is said.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Impact {
    Off,
    /// in a box over the bar, with the files
    Panel,
    /// in a few words at the right of the line
    Line,
}

/// How the pieces of a prompt are cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    None,
    Arrow,
    Round,
    Slant,
    Flame,
    Fade,
    Block,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    /// the color behind, the text over it
    Solid,
    /// a dark shade of the color behind, the text in the color
    Soft,
    /// all of them in the colors of the gradient, from the first to the last
    Gradient,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rows {
    /// the rows above and under the bar
    Around,
    /// what is written on the lines of the bar
    Lines,
    All,
}

/// What the light of the bar follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    Off,
    /// how busy the machine is
    Load,
    Hour,
    /// a failure is noticed for a moment
    Result,
    All,
}

/// What goes around the terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Around {
    Off,
    /// a line above and another below: no columns are taken
    Lines,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pictures {
    Off,
    Auto,
    Kitty,
    Iterm,
    Blocks,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Extras {
    pub impact: Impact,
    pub impact_commands: Vec<String>,
    pub impact_rows: usize,
    pub impact_confirm: usize,
    pub calc: bool,
    pub calc_prefix: String,
    pub calc_decimals: usize,
    /// what a KB is: 1000 or 1024
    pub calc_kb: u32,
    pub calc_copy: bool,
    pub clip_history: usize,
    pub slow_note: f32,
    pub shape: Shape,
    pub shape_fill: Fill,
    pub shape_rows: Rows,
    pub shape_gap: bool,
    pub images: Pictures,
    pub image_rows: usize,
    /// the kinds of files that are looked into, a bit for each (`peek::KINDS`)
    pub previews: u16,
    pub preview_rows: usize,
    pub preview_secrets: bool,
    pub git_recent: usize,
    pub git_refresh: f32,
    /// the message of a commit is written in the panel (or in your editor)
    pub git_message_box: bool,
    pub git_confirm: bool,
    pub git_words: bool,
    /// which agent is asked: `auto`, one of them, a command of one's own, `0`
    pub ai: String,
    pub ai_model: String,
    pub ai_prefix: String,
    /// see what goes before it does
    pub ai_confirm: bool,
    /// seconds
    pub ai_timeout: usize,
    /// say what an agent changed when it ends
    pub agent_changes: bool,
    /// say that one of them waits
    pub agent_notify: bool,
    /// where the repositories are
    pub repos: String,
    /// what goes through the pipes of the line, while it is written
    pub pipe_view: bool,
    pub pipe_rows: usize,
    /// light what is not as the last time in the output of a command
    pub remember_output: bool,
    /// sizes, times and percentages in a color that goes with how much they are
    pub heat: bool,
    /// what compilers, make and cmake print has colors
    pub build_colors: bool,
    /// keep which command made each file
    pub origins: bool,
    pub mood: Mood,
    /// a frame around the terminal (it needs `fixed_bar`)
    pub frame: Around,
    /// it fills up as the command advances
    pub frame_progress: bool,
    /// its color says how things are: a failure, root, ssh
    pub frame_state: bool,
    /// narrower than these columns there is none
    pub frame_below: usize,
    pub frame_tmux: bool,
    /// what is written on it: above (left, center, right) and below
    pub frame_titles: [String; 6],
}

const IMPACTS: [(&str, Impact); 3] = [("panel", Impact::Panel), ("line", Impact::Line), ("0", Impact::Off)];
const SHAPES: [(&str, Shape); 7] =
    [("none", Shape::None), ("arrow", Shape::Arrow), ("round", Shape::Round), ("slant", Shape::Slant), ("flame", Shape::Flame), ("fade", Shape::Fade), ("block", Shape::Block)];
const FILLS: [(&str, Fill); 3] = [("solid", Fill::Solid), ("soft", Fill::Soft), ("gradient", Fill::Gradient)];
const ROWS: [(&str, Rows); 3] = [("around", Rows::Around), ("lines", Rows::Lines), ("all", Rows::All)];
const PICTURES: [(&str, Pictures); 5] = [("auto", Pictures::Auto), ("kitty", Pictures::Kitty), ("iterm", Pictures::Iterm), ("blocks", Pictures::Blocks), ("0", Pictures::Off)];
const MOODS: [(&str, Mood); 5] = [("0", Mood::Off), ("load", Mood::Load), ("hour", Mood::Hour), ("result", Mood::Result), ("all", Mood::All)];
const AROUND: [(&str, Around); 3] = [("0", Around::Off), ("lines", Around::Lines), ("full", Around::Full)];
/// The prompts of the frame, in the order of `Extras::frame_titles`.
pub const FRAME_TITLES: [&str; 6] = ["frame_top_left", "frame_top_center", "frame_top_right", "frame_bottom_left", "frame_bottom_center", "frame_bottom_right"];
const MESSAGES: [(&str, bool); 2] = [("box", true), ("editor", false)];

/// The commands whose files are looked at.
pub const LOOKED_AT: [&str; 11] = ["rm", "rmdir", "mv", "cp", "chmod", "chown", "chgrp", "shred", "truncate", "unlink", "git"];

impl Default for Extras {
    fn default() -> Self {
        Self {
            impact: Impact::Panel,
            impact_commands: LOOKED_AT.iter().map(|s| s.to_string()).collect(),
            impact_rows: 8,
            impact_confirm: 0,
            calc: true,
            calc_prefix: "=".into(),
            calc_decimals: 4,
            calc_kb: 1000,
            calc_copy: false,
            clip_history: 50,
            slow_note: 2.0,
            shape: Shape::None,
            shape_fill: Fill::Solid,
            shape_rows: Rows::Around,
            shape_gap: false,
            images: Pictures::Auto,
            image_rows: 14,
            previews: (1 << crate::peek::KINDS.len()) - 1,
            preview_rows: 14,
            preview_secrets: false,
            git_recent: 10,
            git_refresh: 3.0,
            git_message_box: true,
            git_confirm: true,
            git_words: true,
            ai: "auto".into(),
            ai_model: String::new(),
            ai_prefix: "?".into(),
            ai_confirm: true,
            ai_timeout: 120,
            agent_changes: true,
            agent_notify: true,
            repos: "auto".into(),
            pipe_view: true,
            pipe_rows: 6,
            remember_output: true,
            heat: true,
            build_colors: true,
            origins: true,
            mood: Mood::Off,
            frame: Around::Off,
            frame_progress: true,
            frame_state: true,
            frame_below: 80,
            frame_tmux: true,
            frame_titles: Default::default(),
        }
    }
}

fn one<T: Copy>(key: &str, value: &str, list: &[(&str, T)]) -> Result<T, String> {
    let word = match value.trim().to_ascii_lowercase().as_str() {
        "off" => "0".to_string(),
        w => w.to_string(),
    };
    list.iter().find(|l| l.0 == word || (word == "0" && l.0 == "none")).map(|l| l.1).ok_or_else(|| {
        let names: Vec<&str> = list.iter().map(|l| l.0).collect();
        format!("{key} must be one of {}, not \"{value}\"", names.join(", "))
    })
}

fn name<T: PartialEq>(v: &T, list: &[(&'static str, T)]) -> String {
    list.iter().find(|l| l.1 == *v).map_or(String::new(), |l| l.0.to_string())
}

impl Extras {
    pub const KEYS: [&str; 51] = [
        "impact", "impact_commands", "impact_rows", "impact_confirm", "calc", "calc_prefix", "calc_decimals", "calc_kb", "calc_copy", "clip_history", "slow_note", "bar_shape",
        "bar_shape_fill", "bar_shape_rows", "bar_shape_gap", "images", "image_rows", "previews", "preview_rows", "preview_secrets", "git_recent", "git_refresh", "git_message", "git_confirm", "git_words",
        "ai", "ai_model", "ai_prefix", "ai_confirm", "ai_timeout", "agent_changes", "agent_notify", "repos",
        "pipe_view", "pipe_rows", "remember_output", "heat", "build_colors", "origins", "bar_mood",
        "frame", "frame_progress", "frame_state", "frame_below", "frame_tmux", "frame_top_left", "frame_top_center", "frame_top_right", "frame_bottom_left", "frame_bottom_center", "frame_bottom_right",
    ];

    /// `key = value` of the file. The error is what is wrong with the value.
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let bool = || crate::config::parse_bool_opt(value).ok_or_else(|| format!("{key} must be 0 or 1, not \"{value}\""));
        let number = |from: usize, to: usize| {
            value.trim().parse::<usize>().ok().filter(|n| (from..=to).contains(n)).ok_or_else(|| format!("{key} must be a number from {from} to {to}, not \"{value}\""))
        };
        match key {
            "impact" => self.impact = one(key, if value.trim() == "1" { "panel" } else { value }, &IMPACTS)?,
            "impact_commands" => {
                let words: Vec<String> = value.split([' ', ',']).filter(|w| !w.is_empty()).map(str::to_string).collect();
                if let Some(w) = words.iter().find(|w| !LOOKED_AT.contains(&w.as_str())) {
                    return Err(format!("impact_commands knows {}, not \"{w}\"", LOOKED_AT.join(", ")));
                }
                self.impact_commands = words;
            }
            "impact_rows" => self.impact_rows = number(1, 30)?,
            "impact_confirm" => self.impact_confirm = number(0, 1_000_000)?,
            "calc" => self.calc = bool()?,
            "calc_prefix" => {
                let p = value.trim();
                if p.is_empty() || p.chars().count() > 3 || p.chars().any(|c| c.is_alphanumeric() || c.is_whitespace()) {
                    return Err(format!("calc_prefix is one to three signs, like = or :=, not \"{value}\""));
                }
                self.calc_prefix = p.to_string();
            }
            "calc_decimals" => self.calc_decimals = number(0, 12)?,
            "calc_kb" => self.calc_kb = one(key, value, &[("1000", 1000), ("1024", 1024)])?,
            "calc_copy" => self.calc_copy = bool()?,
            "clip_history" => self.clip_history = number(0, 1000)?,
            "slow_note" => {
                self.slow_note = value.trim().parse::<f32>().ok().filter(|n| *n == 0.0 || (1.1..=100.0).contains(n)).ok_or_else(|| format!("slow_note is how many times slower (1.1 at least; 0: never), not \"{value}\""))?;
            }
            "bar_shape" => self.shape = one(key, value, &SHAPES)?,
            "bar_shape_fill" => self.shape_fill = one(key, value, &FILLS)?,
            "bar_shape_rows" => self.shape_rows = one(key, value, &ROWS)?,
            "bar_shape_gap" => self.shape_gap = bool()?,
            "images" => self.images = one(key, if value.trim() == "1" { "auto" } else { value }, &PICTURES)?,
            "image_rows" => self.image_rows = number(4, 60)?,
            "previews" => self.previews = crate::peek::parse_kinds(value)?,
            "preview_rows" => self.preview_rows = number(3, 60)?,
            "preview_secrets" => self.preview_secrets = bool()?,
            "git_recent" => self.git_recent = number(0, 200)?,
            "git_refresh" => {
                self.git_refresh = value.trim().parse::<f32>().ok().filter(|n| *n == 0.0 || (0.5..=3600.0).contains(n)).ok_or_else(|| format!("git_refresh is seconds (0.5 at least; 0: only when you ask), not \"{value}\""))?;
            }
            "git_message" => self.git_message_box = one(key, value, &MESSAGES)?,
            "git_confirm" => self.git_confirm = bool()?,
            "git_words" => self.git_words = bool()?,
            "ai" => {
                self.ai = match value.trim() {
                    "" => return Err("ai is auto, the name of an agent, a command that reads the question from its input, or 0".into()),
                    "off" => "0".into(),
                    "1" => "auto".into(),
                    v => v.to_string(),
                }
            }
            "ai_model" => self.ai_model = value.trim().to_string(),
            "ai_prefix" => {
                let p = value.trim();
                if p.is_empty() || p.chars().count() > 3 || p.chars().any(|c| c.is_alphanumeric() || c.is_whitespace()) {
                    return Err(format!("ai_prefix is one to three signs, like ? or ??, not \"{value}\""));
                }
                self.ai_prefix = p.to_string();
            }
            "ai_confirm" => self.ai_confirm = bool()?,
            "ai_timeout" => self.ai_timeout = number(5, 3600)?,
            "agent_changes" => self.agent_changes = bool()?,
            "agent_notify" => self.agent_notify = bool()?,
            "repos" => self.repos = if value.trim().is_empty() { "auto".into() } else { value.trim().to_string() },
            "pipe_view" => self.pipe_view = bool()?,
            "pipe_rows" => self.pipe_rows = number(0, 30)?,
            "remember_output" => self.remember_output = bool()?,
            "heat" => self.heat = bool()?,
            "build_colors" => self.build_colors = bool()?,
            "origins" => self.origins = bool()?,
            "bar_mood" => self.mood = one(key, if value.trim() == "1" { "all" } else { value }, &MOODS)?,
            "frame" => self.frame = one(key, if value.trim() == "1" { "full" } else { value }, &AROUND)?,
            "frame_progress" => self.frame_progress = bool()?,
            "frame_state" => self.frame_state = bool()?,
            "frame_below" => self.frame_below = number(0, 1000)?,
            "frame_tmux" => self.frame_tmux = bool()?,
            k if FRAME_TITLES.contains(&k) => self.frame_titles[FRAME_TITLES.iter().position(|t| *t == k).unwrap_or(0)] = value.to_string(),
            _ => return Err(format!("unknown key \"{key}\"")),
        }
        Ok(())
    }

    /// The value of `key`, as it would be written.
    pub fn text(&self, key: &str) -> String {
        let b = |v: bool| if v { "1" } else { "0" }.to_string();
        match key {
            "impact" => name(&self.impact, &IMPACTS),
            "impact_commands" => self.impact_commands.join(" "),
            "impact_rows" => self.impact_rows.to_string(),
            "impact_confirm" => self.impact_confirm.to_string(),
            "calc" => b(self.calc),
            "calc_prefix" => self.calc_prefix.clone(),
            "calc_decimals" => self.calc_decimals.to_string(),
            "calc_kb" => self.calc_kb.to_string(),
            "calc_copy" => b(self.calc_copy),
            "clip_history" => self.clip_history.to_string(),
            "slow_note" => self.slow_note.to_string(),
            "bar_shape" => name(&self.shape, &SHAPES),
            "bar_shape_fill" => name(&self.shape_fill, &FILLS),
            "bar_shape_rows" => name(&self.shape_rows, &ROWS),
            "bar_shape_gap" => b(self.shape_gap),
            "images" => name(&self.images, &PICTURES),
            "image_rows" => self.image_rows.to_string(),
            "previews" => crate::peek::kinds_text(self.previews),
            "preview_rows" => self.preview_rows.to_string(),
            "preview_secrets" => b(self.preview_secrets),
            "git_recent" => self.git_recent.to_string(),
            "git_refresh" => self.git_refresh.to_string(),
            "git_message" => name(&self.git_message_box, &MESSAGES),
            "git_confirm" => b(self.git_confirm),
            "git_words" => b(self.git_words),
            "ai" => self.ai.clone(),
            "ai_model" => self.ai_model.clone(),
            "ai_prefix" => self.ai_prefix.clone(),
            "ai_confirm" => b(self.ai_confirm),
            "ai_timeout" => self.ai_timeout.to_string(),
            "agent_changes" => b(self.agent_changes),
            "agent_notify" => b(self.agent_notify),
            "repos" => self.repos.clone(),
            "pipe_view" => b(self.pipe_view),
            "pipe_rows" => self.pipe_rows.to_string(),
            "remember_output" => b(self.remember_output),
            "heat" => b(self.heat),
            "build_colors" => b(self.build_colors),
            "origins" => b(self.origins),
            "bar_mood" => name(&self.mood, &MOODS),
            "frame" => name(&self.frame, &AROUND),
            "frame_progress" => b(self.frame_progress),
            "frame_state" => b(self.frame_state),
            "frame_below" => self.frame_below.to_string(),
            "frame_tmux" => b(self.frame_tmux),
            k if FRAME_TITLES.contains(&k) => self.frame_titles[FRAME_TITLES.iter().position(|t| *t == k).unwrap_or(0)].clone(),
            _ => String::new(),
        }
    }
}

/// What `key` is if the file says nothing.
pub fn default_text(key: &str) -> &'static str {
    static ALL: std::sync::OnceLock<Vec<(&str, String)>> = std::sync::OnceLock::new();
    let all = ALL.get_or_init(|| Extras::KEYS.iter().map(|k| (*k, Extras::default().text(k))).collect());
    all.iter().find(|a| a.0 == key).map_or("", |a| a.1.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_option_is_read_back_as_it_was_written() {
        let d = Extras::default();
        for k in Extras::KEYS {
            let mut o = Extras::default();
            o.set(k, &d.text(k)).unwrap();
            assert_eq!(o, d, "{k}");
        }
        let mut o = Extras::default();
        for (k, v) in [("impact", "line"), ("bar_shape", "slant"), ("bar_shape_fill", "soft"), ("images", "blocks"), ("calc_prefix", ":="), ("calc_kb", "1024"), ("slow_note", "0"), ("git_message", "editor"), ("impact_commands", "rm mv"), ("previews", "text dirs pdf"), ("previews", "0"), ("bar_mood", "hour"), ("pipe_rows", "0"), ("frame", "lines"), ("frame_below", "0"), ("frame_top_left", "\\w")] {
            o.set(k, v).unwrap();
            assert_eq!(o.text(k), v, "{k}");
        }
        for (k, v) in [("impact", "maybe"), ("bar_shape", "star"), ("calc_prefix", "x"), ("calc_kb", "1"), ("slow_note", "1"), ("impact_commands", "ls"), ("image_rows", "2"), ("git_refresh", "-1"), ("previews", "text films"), ("bar_mood", "sad"), ("frame", "round"), ("heat", "hot")] {
            assert!(o.set(k, v).is_err(), "{k} = {v}");
        }
    }
}
