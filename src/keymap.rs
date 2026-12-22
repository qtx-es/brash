//! The keys of brash's own actions, which `[keys]` in brash.conf can change:
//!
//! ```text
//! [keys]
//! cd_back = "alt+left"
//! cd_forward = "alt+right"
//! variables = "alt+v"
//! ```
//!
//! A key is its modifiers (`ctrl`, `alt`, `shift`) and a name, joined with `+`: `alt+left`,
//! `ctrl+shift+k`, `alt+[`, `f5`. `none` takes the action off the keyboard.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Key {
    code: KeyCode,
    mods: KeyModifiers,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    CdBack,
    CdForward,
    Variables,
    Jobs,
    /// `sudo ` before what is written (the last command, on an empty line)
    Sudo,
    /// the recipes you keep
    Recipes,
    /// `↑` through the commands that begin like what is written
    HistoryUp,
    HistoryDown,
    /// the panes of tmux with brash (`brash-panes`)
    Panes,
    /// the line, in a pane beside (`brash-beside`)
    Beside,
    /// the panel of git (`brash-git`)
    Git,
    /// what was copied before (`brash-clips`)
    Clips,
    /// who listens on each port (`brash-ports`)
    Ports,
    /// what is in a file (`brash-peek`)
    Peek,
    /// why it failed (`brash-why`)
    Why,
    /// the agents that are open (`brash-agents`)
    Agents,
    /// what the line would change, tried apart (`brash-rehearse`)
    Rehearse,
    /// the number under the cursor, moved with the arrows
    Knob,
}

/// Every action: its name in `[keys]`, and its key if the file says nothing.
pub const ACTIONS: [(Action, &str, &str); 18] = [
    (Action::CdBack, "cd_back", "alt+left"),
    (Action::CdForward, "cd_forward", "alt+right"),
    (Action::Variables, "variables", "alt+v"),
    (Action::Jobs, "jobs", "alt+j"),
    (Action::Sudo, "sudo", "alt+s"),
    (Action::Recipes, "recipes", "alt+r"),
    (Action::HistoryUp, "history_up", "alt+up"),
    (Action::HistoryDown, "history_down", "alt+down"),
    (Action::Panes, "panes", "alt+w"),
    (Action::Beside, "beside", "alt+x"),
    (Action::Git, "git", "alt+g"),
    (Action::Clips, "clips", "alt+k"),
    (Action::Ports, "ports", "alt+n"),
    (Action::Peek, "peek", "alt+i"),
    (Action::Why, "why", "alt+a"),
    (Action::Agents, "agents", "alt+m"),
    (Action::Rehearse, "rehearse", "alt+z"),
    (Action::Knob, "knob", "alt++"),
];

/// A key as it is compared: letters lowercase, with shift told apart only where it means
/// something (a `$` arrives with or without it, depending on the terminal).
fn normal(code: KeyCode, mods: KeyModifiers) -> (KeyCode, KeyModifiers) {
    let mut mods = mods & (KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SHIFT);
    match code {
        KeyCode::BackTab => (KeyCode::Tab, mods | KeyModifiers::SHIFT),
        KeyCode::Char(c) if c.is_alphabetic() => {
            if c.is_uppercase() {
                mods |= KeyModifiers::SHIFT;
            }
            (KeyCode::Char(c.to_lowercase().next().unwrap_or(c)), mods)
        }
        KeyCode::Char(c) => (KeyCode::Char(c), mods - KeyModifiers::SHIFT),
        _ => (code, mods),
    }
}

impl Key {
    /// `None` for `none` (and an empty value): no key.
    pub fn parse(text: &str) -> Result<Option<Key>, String> {
        let text = text.trim();
        if text.is_empty() || text.eq_ignore_ascii_case("none") {
            return Ok(None);
        }
        let parts: Vec<&str> = text.split('+').collect();
        // (`alt++` is alt and the plus sign)
        let (name, mods) = match parts.split_last() {
            Some((&"", rest)) if !rest.is_empty() => ("+", &rest[..rest.len() - 1]),
            Some((name, rest)) => (*name, rest),
            None => return Err(format!("\"{text}\" is not a key")),
        };
        let mut m = KeyModifiers::empty();
        for part in mods {
            match part.trim().to_ascii_lowercase().as_str() {
                "ctrl" | "control" | "c" => m |= KeyModifiers::CONTROL,
                "alt" | "meta" | "m" | "option" => m |= KeyModifiers::ALT,
                "shift" | "s" => m |= KeyModifiers::SHIFT,
                other => return Err(format!("\"{other}\" is not ctrl, alt or shift (in \"{text}\")")),
            }
        }
        let lower = name.trim().to_ascii_lowercase();
        let code = match lower.as_str() {
            "left" => KeyCode::Left,
            "right" => KeyCode::Right,
            "up" => KeyCode::Up,
            "down" => KeyCode::Down,
            "home" => KeyCode::Home,
            "end" => KeyCode::End,
            "pageup" | "pgup" => KeyCode::PageUp,
            "pagedown" | "pgdn" | "pgdown" => KeyCode::PageDown,
            "enter" | "return" => KeyCode::Enter,
            "tab" => KeyCode::Tab,
            "esc" | "escape" => KeyCode::Esc,
            "space" => KeyCode::Char(' '),
            "backspace" => KeyCode::Backspace,
            "delete" | "del" => KeyCode::Delete,
            "insert" | "ins" => KeyCode::Insert,
            f if f.len() > 1 && f.starts_with('f') && f[1..].chars().all(|c| c.is_ascii_digit()) => match f[1..].parse::<u8>() {
                Ok(n) if (1..=24).contains(&n) => KeyCode::F(n),
                _ => return Err(format!("\"{name}\" is not a key (f1 to f24)")),
            },
            _ if name.chars().count() == 1 => KeyCode::Char(name.chars().next().unwrap_or(' ')),
            _ => return Err(format!("\"{name}\" is not a key (a character, or left, right, up, down, home, end, enter, tab, esc, space, f1...)")),
        };
        // a key that is only a letter would be typed text
        if m.is_empty() && matches!(code, KeyCode::Char(_)) {
            return Err(format!("\"{text}\" would be text you type: add ctrl or alt"));
        }
        let (code, mods) = normal(code, m);
        Ok(Some(Key { code, mods }))
    }

    pub fn matches(&self, key: &KeyEvent) -> bool {
        normal(key.code, key.modifiers) == (self.code, self.mods)
    }

    /// How it is written for whoever reads it (`Alt+←`).
    pub fn label(&self) -> String {
        let mut out = String::new();
        for (m, name) in [(KeyModifiers::CONTROL, "Ctrl+"), (KeyModifiers::ALT, "Alt+"), (KeyModifiers::SHIFT, "Shift+")] {
            if self.mods.contains(m) {
                out.push_str(name);
            }
        }
        match self.code {
            KeyCode::Left => out.push('←'),
            KeyCode::Right => out.push('→'),
            KeyCode::Up => out.push('↑'),
            KeyCode::Down => out.push('↓'),
            KeyCode::Char(' ') => out.push_str("Space"),
            KeyCode::Char(c) => out.extend(c.to_uppercase()),
            KeyCode::F(n) => out.push_str(&format!("F{n}")),
            other => out.push_str(&format!("{other:?}")),
        }
        out
    }

    /// How it is written in `[keys]` (`alt+left`).
    pub fn text(&self) -> String {
        let mut out = String::new();
        for (m, name) in [(KeyModifiers::CONTROL, "ctrl+"), (KeyModifiers::ALT, "alt+"), (KeyModifiers::SHIFT, "shift+")] {
            if self.mods.contains(m) {
                out.push_str(name);
            }
        }
        match self.code {
            KeyCode::Left => out.push_str("left"),
            KeyCode::Right => out.push_str("right"),
            KeyCode::Up => out.push_str("up"),
            KeyCode::Down => out.push_str("down"),
            KeyCode::Home => out.push_str("home"),
            KeyCode::End => out.push_str("end"),
            KeyCode::PageUp => out.push_str("pageup"),
            KeyCode::PageDown => out.push_str("pagedown"),
            KeyCode::Enter => out.push_str("enter"),
            KeyCode::Tab => out.push_str("tab"),
            KeyCode::Esc => out.push_str("esc"),
            KeyCode::Backspace => out.push_str("backspace"),
            KeyCode::Delete => out.push_str("delete"),
            KeyCode::Insert => out.push_str("insert"),
            KeyCode::Char(' ') => out.push_str("space"),
            KeyCode::Char(c) => out.push(c),
            KeyCode::F(n) => out.push_str(&format!("f{n}")),
            other => out.push_str(&format!("{other:?}").to_lowercase()),
        }
        out
    }

    /// Is it the plain `Alt+←` or `Alt+→`, which also move by words on the line?
    pub fn moves_by_words(&self) -> bool {
        self.mods == KeyModifiers::ALT && matches!(self.code, KeyCode::Left | KeyCode::Right)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Keymap {
    keys: [Option<Key>; ACTIONS.len()],
}

impl Default for Keymap {
    fn default() -> Self {
        let mut keys = [None; ACTIONS.len()];
        for (i, (_, _, key)) in ACTIONS.iter().enumerate() {
            keys[i] = Key::parse(key).ok().flatten();
        }
        Keymap { keys }
    }
}

impl Keymap {
    /// The key of the action `name`, as `[keys]` writes it (`none` if it has none).
    pub fn text_of(&self, name: &str) -> String {
        ACTIONS.iter().position(|a| a.1 == name).and_then(|i| self.keys[i]).map_or("none".to_string(), |k| k.text())
    }

    /// Give `action` (named as in `[keys]`) the key written in `text`.
    pub fn set(&mut self, name: &str, text: &str) -> Result<(), String> {
        let Some(i) = ACTIONS.iter().position(|a| a.1 == name) else {
            let names: Vec<&str> = ACTIONS.iter().map(|a| a.1).collect();
            return Err(format!("unknown key \"{name}\" in [keys] (the actions are {})", names.join(", ")));
        };
        self.keys[i] = Key::parse(text)?;
        Ok(())
    }

    /// The action this key is for.
    pub fn action(&self, key: &KeyEvent) -> Option<Action> {
        let i = self.keys.iter().position(|k| k.is_some_and(|k| k.matches(key)))?;
        Some(ACTIONS[i].0)
    }

    pub fn key_of(&self, action: Action) -> Option<Key> {
        self.keys[ACTIONS.iter().position(|a| a.0 == action)?]
    }

    /// The key of `action` as it is written, or an empty text if it has none.
    pub fn label(&self, action: Action) -> String {
        self.key_of(action).map(|k| k.label()).unwrap_or_default()
    }

    /// Two actions on one key: what is said about it.
    pub fn clashes(&self) -> Vec<String> {
        let mut out = Vec::new();
        for i in 0..self.keys.len() {
            for j in i + 1..self.keys.len() {
                if self.keys[i].is_some() && self.keys[i] == self.keys[j] {
                    out.push(format!("{} and {} are on the same key ({}): the first one wins", ACTIONS[i].1, ACTIONS[j].1, self.keys[i].map(|k| k.label()).unwrap_or_default()));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_key_is_written_as_it_is_read() {
        use super::*;
        for text in ["alt+left", "ctrl+alt+j", "f5", "alt+up", "ctrl+shift+k", "alt+[", "alt+space"] {
            let key = Key::parse(text).unwrap().unwrap();
            assert_eq!(Key::parse(&key.text()).unwrap(), Some(key), "{text}");
        }
        assert_eq!(Keymap::default().text_of("jobs"), "alt+j");
    }

    use super::*;

    fn ev(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, mods)
    }

    #[test]
    fn keys_are_read_in_any_case_and_order() {
        let k = Key::parse("Ctrl+Shift+K").unwrap().unwrap();
        assert!(k.matches(&ev(KeyCode::Char('K'), KeyModifiers::CONTROL | KeyModifiers::SHIFT)));
        assert!(k.matches(&ev(KeyCode::Char('k'), KeyModifiers::SHIFT | KeyModifiers::CONTROL)));
        assert!(!k.matches(&ev(KeyCode::Char('k'), KeyModifiers::CONTROL)));
        assert_eq!(k.label(), "Ctrl+Shift+K");
        assert_eq!(Key::parse("none").unwrap(), None);
        assert_eq!(Key::parse("").unwrap(), None);
    }

    #[test]
    fn symbols_do_not_care_for_shift() {
        let k = Key::parse("alt+$").unwrap().unwrap();
        assert!(k.matches(&ev(KeyCode::Char('$'), KeyModifiers::ALT)));
        assert!(k.matches(&ev(KeyCode::Char('$'), KeyModifiers::ALT | KeyModifiers::SHIFT)));
        let plus = Key::parse("alt++").unwrap().unwrap();
        assert!(plus.matches(&ev(KeyCode::Char('+'), KeyModifiers::ALT)));
    }

    #[test]
    fn names_of_keys() {
        assert_eq!(Key::parse("alt+left").unwrap().unwrap().label(), "Alt+←");
        assert_eq!(Key::parse("f5").unwrap().unwrap().label(), "F5");
        assert_eq!(Key::parse("ctrl+space").unwrap().unwrap().label(), "Ctrl+Space");
        assert!(Key::parse("hyper+x").is_err());
        assert!(Key::parse("alt+nothing").is_err());
        assert!(Key::parse("f99").is_err());
        // a bare letter would be text
        assert!(Key::parse("v").is_err());
    }

    #[test]
    fn the_defaults_and_the_changes() {
        let mut map = Keymap::default();
        assert_eq!(map.action(&ev(KeyCode::Left, KeyModifiers::ALT)), Some(Action::CdBack));
        assert_eq!(map.action(&ev(KeyCode::Right, KeyModifiers::ALT)), Some(Action::CdForward));
        assert_eq!(map.action(&ev(KeyCode::Char('v'), KeyModifiers::ALT)), Some(Action::Variables));
        assert_eq!(map.action(&ev(KeyCode::Char('v'), KeyModifiers::CONTROL)), None);
        map.set("cd_back", "ctrl+[").unwrap();
        map.set("variables", "none").unwrap();
        assert_eq!(map.action(&ev(KeyCode::Left, KeyModifiers::ALT)), None);
        assert_eq!(map.action(&ev(KeyCode::Char('['), KeyModifiers::CONTROL)), Some(Action::CdBack));
        assert_eq!(map.action(&ev(KeyCode::Char('v'), KeyModifiers::ALT)), None);
        assert!(map.set("nothing", "alt+x").unwrap_err().contains("unknown key"));
        assert!(map.clashes().is_empty());
        map.set("cd_forward", "ctrl+[").unwrap();
        assert_eq!(map.clashes().len(), 1);
    }

    #[test]
    fn the_word_movement_keys_are_known() {
        assert!(Key::parse("alt+left").unwrap().unwrap().moves_by_words());
        assert!(!Key::parse("ctrl+alt+left").unwrap().unwrap().moves_by_words());
        assert!(!Key::parse("alt+up").unwrap().unwrap().moves_by_words());
    }
}
