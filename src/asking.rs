//! `Tab` asks other programs (fish, bash-completion) what goes on the line, and they can take their time. They are
//! asked apart: the bar goes on, and what they say is shown when it comes.
//!
//! For a moment (`GRACE`) what is typed next waits for the answer, so `git che`, `Tab`, `Enter` typed in one go does
//! what it says. After it nobody waits: the files are shown meanwhile, and what you write is written.

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::App;
use crate::completion::{complete_for_tab, files_meanwhile, get_word_boundary};

/// How long the keys wait for the answer.
const GRACE: Duration = Duration::from_millis(250);
/// How long an answer is good for the same line in the same directory (and no longer than the next command).
const GOOD: Duration = Duration::from_secs(5);

/// What completes the word, and what each one is.
type Found = (Vec<String>, HashMap<String, String>);

/// A question that was not answered yet.
struct Question {
    answer: Receiver<Found>,
    /// the line when it was asked: up to the cursor, and all of it
    line: String,
    input: Vec<char>,
    cursor: usize,
    /// where the word begins
    start: usize,
    /// `Tab` was pressed (else the word of an open list was changed)
    tab: bool,
    at: Instant,
    /// it takes longer than `GRACE`: nobody waits for it any more
    late: bool,
}

#[derive(Default)]
pub struct Asking {
    question: Option<Question>,
    /// typed while the answer was waited for
    pub(crate) keys: VecDeque<KeyEvent>,
    /// what was answered: the line, the directory, when
    known: Vec<(String, String, Instant, Found)>,
}

impl Asking {
    /// Is somebody being asked?
    pub fn open(&self) -> bool {
        self.question.is_some()
    }
}

/// Is `line` the one that was asked, with more letters of the same word?
fn goes_on(asked: &str, line: &str) -> bool {
    line.strip_prefix(asked).is_some_and(|more| more.chars().all(char::is_alphanumeric))
}

fn writes(key: &KeyEvent) -> bool {
    !key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) && matches!(key.code, KeyCode::Char(_) | KeyCode::Backspace)
}

impl App {
    /// What completes the word that begins at `start`, if it is known now. `None`: it has been asked, and
    /// `tick_asking` will show it.
    pub(crate) fn find(&mut self, start: usize, tab: bool) -> Option<Vec<String>> {
        let line: String = self.input_chars[..self.input_cursor].iter().collect();
        let word: String = self.input_chars[start..self.input_cursor].iter().collect();
        // more letters of the same word: no need to ask again
        let narrowed = self.completion_pool.as_ref().and_then(|(asked, pool)| {
            let more = line.strip_prefix(asked.as_str()).filter(|more| more.chars().all(char::is_alphanumeric))?;
            let begun = asked.chars().count() > start && !asked.ends_with(['/', '=']);
            let left: Vec<String> = pool.iter().filter(|c| c.starts_with(&word)).cloned().collect();
            (begun && !more.is_empty() && !left.is_empty()).then_some(left)
        });
        if narrowed.is_some() {
            return narrowed;
        }
        let known = self.asking.known.iter().find(|(l, cwd, at, _)| *l == line && *cwd == self.cwd && at.elapsed() < GOOD).map(|k| k.3.clone());
        let c = &self.config;
        let (anywhere, from) = (c.completion_anywhere, c.completion_from);
        if known.is_none() && crate::completion::asks_others(&self.input_chars, self.input_cursor, from) {
            // (somebody slow is already asked for this word: what they say will do, without asking for every letter)
            let slow = self.asking.question.as_ref().filter(|q| q.late);
            if !tab && slow.is_some_and(|q| q.start == start && goes_on(&q.line, &line)) {
                return None;
            }
            let late = !tab && slow.is_some();
            let (tx, answer) = channel();
            let (input, cursor, cwd) = (self.input_chars.clone(), self.input_cursor, self.cwd.clone());
            let asked = input.clone();
            std::thread::spawn(move || {
                let _ = tx.send(complete_for_tab(&asked, cursor, &cwd, anywhere, from));
                crate::wake::wake();
            });
            self.asking.question = Some(Question { answer, line, input, cursor, start, tab, at: Instant::now(), late });
            return None;
        }
        let (found, notes) = known.unwrap_or_else(|| complete_for_tab(&self.input_chars, self.input_cursor, &self.cwd, anywhere, from));
        self.completion_notes = notes;
        self.completion_pool = Some((line, found.clone()));
        Some(found)
    }

    /// Are the keys waiting for an answer?
    pub fn awaits_answer(&self) -> bool {
        self.asking.question.as_ref().is_some_and(|q| !q.late)
    }

    /// Is somebody still being asked, and does the line stay as it was?
    fn same_question(&self) -> bool {
        self.asking.question.as_ref().is_some_and(|q| q.input == self.input_chars && q.cursor == self.input_cursor)
    }

    /// Typed while somebody is asked. True: it is kept, or there is nothing more to do with it.
    pub(crate) fn key_while_asking(&mut self, key: &KeyEvent) -> bool {
        let Some(q) = self.asking.question.as_ref() else { return false };
        let leaves = key.code == KeyCode::Esc || key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c');
        if leaves {
            let late = q.late;
            self.forget_question();
            return key.code == KeyCode::Esc && !late;
        }
        if !q.late {
            // (the letters that narrow an open list have nothing to wait for)
            let waits = q.tab || !writes(key) || !self.asking.keys.is_empty();
            if waits {
                self.asking.keys.push_back(*key);
            }
            return waits;
        }
        if key.code == KeyCode::Tab && self.completions.is_empty() && self.same_question() {
            return true; // it is on its way
        }
        if !writes(key) {
            self.asking.question = None;
        }
        false
    }

    /// The answer is of no use any more (another line, a command that runs).
    pub(crate) fn forget_question(&mut self) {
        self.asking.question = None;
        self.asking.keys.clear();
    }

    /// A command may change what was answered (`git branch new`).
    pub(crate) fn forget_answers(&mut self) {
        self.asking.known.clear();
    }

    /// What was kept is for now (before a paste, for one). True: brash is to be left.
    pub(crate) fn type_kept(&mut self) -> bool {
        while !self.awaits_answer() {
            let Some(key) = self.asking.keys.pop_front() else { break };
            if self.handle_key(key) {
                return true;
            }
        }
        false
    }

    /// Nobody waits for the answer from now on.
    pub(crate) fn stop_waiting(&mut self) -> bool {
        if let Some(q) = self.asking.question.as_mut() {
            q.late = true;
        }
        self.type_kept()
    }

    /// Show the answer if it came; if it takes long, the files meanwhile. True: brash is to be left (`Ctrl+D` was
    /// among what was typed).
    pub fn tick_asking(&mut self) -> bool {
        let Some(q) = self.asking.question.as_ref() else { return false };
        match q.answer.try_recv() {
            Ok(found) => self.answered(found),
            Err(TryRecvError::Disconnected) => self.asking.question = None,
            Err(TryRecvError::Empty) if !q.late && q.at.elapsed() >= GRACE => {
                let (tab, start) = (q.tab, q.start);
                if tab && self.same_question() {
                    let files = files_meanwhile(&self.input_chars, self.input_cursor, &self.cwd, self.config.completion_anywhere);
                    if files.is_empty() {
                        self.show_toast("asking what goes here…");
                    } else {
                        // (nothing is put on the line: what you want may be still to come)
                        self.show_list(start, files);
                    }
                }
                return self.stop_waiting();
            }
            Err(TryRecvError::Empty) => return false,
        }
        self.type_kept()
    }

    fn answered(&mut self, found: Found) {
        let same = self.same_question();
        let Some(q) = self.asking.question.take() else { return };
        self.asking.known.retain(|k| k.2.elapsed() < GOOD);
        self.asking.known.push((q.line.clone(), self.cwd.clone(), Instant::now(), found.clone()));
        if self.is_running() || self.recall.is_some() || self.palette.is_some() {
            return;
        }
        let line: String = self.input_chars[..self.input_cursor.min(self.input_chars.len())].iter().collect();
        if same {
            (self.completion_notes, self.completion_pool) = (found.1, Some((q.line, found.0.clone())));
            // (one that took long is not put on the line: it could come just when you press Enter)
            if (!q.tab || q.late) && !self.completion_chosen {
                self.show_list(q.start, found.0);
            } else if !self.completion_chosen {
                self.dismiss_completions();
                self.offer(q.start, found.0);
            }
        } else if goes_on(&q.line, &line) && !self.completion_chosen && get_word_boundary(&self.input_chars, self.input_cursor) == q.start {
            // you went on writing the word: those that go on being so
            let word: String = self.input_chars[q.start..self.input_cursor].iter().collect();
            let left: Vec<String> = found.0.iter().filter(|c| c.starts_with(&word)).cloned().collect();
            (self.completion_notes, self.completion_pool) = (found.1, Some((q.line, found.0)));
            self.dismiss_completions();
            self.show_list(q.start, left);
        }
    }
}
