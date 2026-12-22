//! `brash-sky`: the commits of all the branches as a sky, each branch a constellation. Time goes from left to right; yours
//! shine more.

use std::collections::HashMap;

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};

use crate::ai::bold;
use crate::gitrepo::Node;
use crate::stage::{self, faint, Next, Out, Scene};

/// The most commits that are looked at.
pub const MOST: usize = 1500;
/// The columns from one commit to the next.
const STEP: usize = 3;

struct Star {
    node: Node,
    lane: usize,
    /// the positions of those before it, if they are among these
    parents: Vec<usize>,
}

pub struct View {
    name: String,
    /// the newest first
    stars: Vec<Star>,
    lanes: usize,
    chosen: usize,
    /// the column of the sky at the left edge
    left: usize,
    moved: bool,
    drawn: Vec<(u16, u16, usize)>,
}

/// The lane of each commit: a branch keeps its own until it joins another.
fn lanes(nodes: &[Node]) -> (Vec<usize>, usize) {
    let mut waits: Vec<Option<&str>> = Vec::new();
    let mut out = Vec::new();
    for n in nodes {
        let hash = n.commit.hash.as_str();
        let free = |w: &mut Vec<Option<&str>>| {
            w.iter().position(Option::is_none).unwrap_or_else(|| {
                w.push(None);
                w.len() - 1
            })
        };
        let lane = waits.iter().position(|w| *w == Some(hash)).unwrap_or_else(|| free(&mut waits));
        waits.iter_mut().filter(|w| **w == Some(hash)).for_each(|w| *w = None);
        for (i, p) in n.parents.iter().enumerate() {
            if !waits.contains(&Some(p.as_str())) {
                let l = if i == 0 { lane } else { free(&mut waits) };
                waits[l] = Some(p);
            }
        }
        out.push(lane);
    }
    let n = waits.len();
    (out, n)
}

/// Something that is always the same for the same place, from 0 to 1.
fn chance(a: usize, b: usize) -> f32 {
    let mut x = (a as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (b as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
    x = (x ^ (x >> 31)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    ((x >> 40) & 0xffff) as f32 / 65535.0
}

impl View {
    pub fn new(name: String, nodes: Vec<Node>) -> View {
        let (lane, count) = lanes(&nodes);
        let place: HashMap<String, usize> = nodes.iter().enumerate().map(|(i, n)| (n.commit.hash.clone(), i)).collect();
        let stars: Vec<Star> = nodes.into_iter().zip(lane).map(|(node, lane)| Star { parents: node.parents.iter().filter_map(|p| place.get(p).copied()).collect(), node, lane }).collect();
        // (it begins where the head is)
        let chosen = stars.iter().position(|s| s.node.commit.refs.split(", ").any(|r| r == "HEAD" || r.starts_with("HEAD ->"))).unwrap_or(0);
        View { name, stars, lanes: count.max(1), chosen, left: 0, moved: true, drawn: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.stars.is_empty()
    }

    fn column(&self, i: usize) -> usize {
        (self.stars.len() - 1 - i) * STEP + 2
    }

    /// The row of a star: the first lane through the middle, the others above and below it, none in a straight line.
    fn row(&self, i: usize, height: usize) -> usize {
        let lane = self.stars[i].lane;
        let half = self.lanes.div_ceil(2);
        let gap = (height as f32 / 2.0 / (half as f32 + 0.6)).min(8.0);
        let side = if lane % 2 == 1 { -1.0 } else { 1.0 };
        let wave = ((i as f32) * 0.55 + lane as f32).sin() * (gap * 0.32) + (chance(i, 7) - 0.5) * gap * 0.35;
        let y = height as f32 / 2.0 + side * lane.div_ceil(2) as f32 * gap + wave;
        (y.round().max(0.0) as usize).min(height.saturating_sub(1))
    }

    fn color(&self, i: usize) -> Color {
        let th = crate::theme::colors();
        let rgb = |c| crate::look::rgb_of(c).unwrap_or(c);
        // the first ones in the colors of the theme, and then around them
        match self.stars[i].lane {
            0 => rgb(th.accent),
            1 => rgb(th.path),
            2 => rgb(th.branch),
            3 => rgb(th.success),
            n => stage::hue(&format!("lane {n}")),
        }
    }

    fn go(&mut self, to: usize) {
        self.chosen = to.min(self.stars.len().saturating_sub(1));
        self.moved = true;
    }
}

/// A line of small dots between two cells, over what is empty.
fn thread(buf: &mut Buffer, area: Rect, from: (i64, i64), to: (i64, i64), color: Color) {
    const DOTS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
    // in dots: two across and four down in each cell
    let (a, b) = ((from.0 * 2, from.1 * 4 + 1), (to.0 * 2, to.1 * 4 + 1));
    let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1);
    let (w, h) = (i64::from(area.width), i64::from(area.height));
    for k in 0..=n {
        // (one yes and one no: it is fainter than a star)
        if k % 2 == 1 {
            continue;
        }
        // (softly out of one and into the other)
        let t = k as f64 / n as f64;
        let s = t * t * (3.0 - 2.0 * t);
        let (x, y) = (a.0 as f64 + (b.0 - a.0) as f64 * t, a.1 as f64 + (b.1 - a.1) as f64 * s);
        let (x, y) = (x.round() as i64, y.round() as i64);
        if x < 0 || y < 0 || x / 2 >= w || y / 4 >= h {
            continue;
        }
        let cell = &mut buf[(area.x + (x / 2) as u16, area.y + (y / 4) as u16)];
        let was = cell.symbol().chars().next().map_or(0, |c| c as u32);
        let was = if (0x2800..0x2900).contains(&was) && cell.fg == color { was - 0x2800 } else { 0 };
        let dots = was | DOTS[(x % 2) as usize][(y % 4) as usize];
        if let Some(c) = char::from_u32(0x2800 + dots) {
            cell.set_char(c).set_fg(color);
        }
    }
}

impl Scene for View {
    fn draw(&mut self, area: Rect, buf: &mut Buffer) {
        let th = crate::theme::colors();
        let mine = self.stars.iter().filter(|s| s.node.mine).count();
        let about = format!("{} commits · {mine} yours", self.stars.len());
        stage::head(area, buf, vec![Span::styled("sky ", bold(th.accent)), Span::raw(self.name.clone())], &about);
        let sky = Rect::new(area.x, area.y + 2, area.width, area.height - 6);
        if self.stars.is_empty() {
            return;
        }
        let (w, h) = (sky.width as usize, sky.height as usize);
        let all = self.stars.len() * STEP + 4;
        let here = self.column(self.chosen);
        // the chosen one stays away from the edges
        if std::mem::take(&mut self.moved) {
            let edge = (w / 5).min(16);
            self.left = self.left.clamp((here + edge).saturating_sub(w), here.saturating_sub(edge));
            self.left = self.left.min(all.saturating_sub(w));
        }
        let night = crate::look::terminal_background();
        let rgb = |c| crate::look::rgb_of(c).unwrap_or(c);
        // the stars that are far away, of nobody (they go by more slowly)
        for y in 0..h {
            for x in 0..w {
                let c = chance(x + self.left / 4, y * 31 + 5);
                if c > 0.985 {
                    buf[(sky.x + x as u16, sky.y + y as u16)].set_symbol(if c > 0.995 { "·" } else { "." }).set_fg(crate::look::mix(night, rgb(th.border), 0.35 + (c - 0.985) * 20.0));
                }
            }
        }
        let at = |i: usize| (self.column(i) as i64 - self.left as i64, self.row(i, h) as i64);
        let near = |x: i64| x > -(w as i64) && x < 2 * w as i64;
        // what the chosen one comes from and goes to is seen better
        let lit = |a: usize, b: usize| a == self.chosen || b == self.chosen;
        for bright in [false, true] {
            for (i, s) in self.stars.iter().enumerate() {
                for &p in s.parents.iter().filter(|p| lit(i, **p) == bright) {
                    let (a, b) = (at(p), at(i));
                    if near(a.0) || near(b.0) {
                        let lane = if self.stars[p].lane > s.lane { p } else { i };
                        let much = if bright { 0.9 } else { 0.42 };
                        thread(buf, sky, a, b, crate::look::mix(night, self.color(lane), much));
                    }
                }
            }
        }
        let mut drawn = Vec::new();
        let mut labels = Vec::new();
        for (i, s) in self.stars.iter().enumerate() {
            let (x, y) = at(i);
            if x < 0 || x >= w as i64 {
                continue;
            }
            let c = &s.node.commit;
            let place = (sky.x + x as u16, sky.y + y as u16);
            let head = c.refs.contains("HEAD");
            let sign = if head { "★" } else if s.parents.len() > 1 { "◆" } else if s.node.mine { "✦" } else { "•" };
            let color = crate::look::mix(night, self.color(i), if s.node.mine || head { 1.0 } else { 0.62 });
            let cell = &mut buf[place];
            cell.set_symbol(sign).set_fg(color);
            if s.node.mine || head {
                cell.modifier.insert(Modifier::BOLD);
            }
            if i == self.chosen {
                cell.set_style(Style::default().fg(night).bg(rgb(th.warn)));
            }
            drawn.push((place.0, place.1, i));
            if !c.refs.is_empty() {
                labels.push((place, i));
            }
        }
        self.drawn = drawn;
        // the names of the branches and the tags, where there is room: nothing is written over a star
        for ((x, y), i) in labels {
            let c = &self.stars[i].node.commit;
            // (the one of the server says nothing if the branch here is at the same place)
            let names: Vec<String> = c.refs.split(", ").map(|r| r.trim_start_matches("HEAD -> ").replace("tag: ", "")).filter(|r| r != "HEAD" && !r.ends_with("/HEAD")).collect();
            let names: Vec<&String> = names.iter().filter(|n| !names.iter().any(|m| n.ends_with(&format!("/{m}")) && *n != m)).collect();
            let Some(first) = names.first() else { continue };
            let mut text = crate::peek::cut(first, 24);
            if names.len() > 1 {
                text.push_str(&format!(" +{}", names.len() - 1));
            }
            let len = Span::raw(&*text).width() as u16;
            let free = |y: u16| y >= sky.y && y < sky.bottom() && x + len < sky.right() && (x..x + len).all(|x| matches!(buf[(x, y)].symbol(), " " | "." | "·"));
            let Some(row) = [y.wrapping_sub(1), y + 1].into_iter().find(|r| free(*r)) else { continue };
            buf.set_string(x, row, &text, Style::default().fg(crate::look::mix(night, self.color(i), 0.85)).add_modifier(Modifier::ITALIC));
        }
        // where it is in all of time
        if all > w {
            let (from, to) = (self.left * w / all, ((self.left + w) * w / all).min(w));
            for x in from..to {
                buf[(area.x + x as u16, area.y + 1)].set_symbol("━").set_fg(th.accent);
            }
        }
        stage::rule(area, area.bottom() - 4, buf, th.border);
        let row = |k: u16| Rect::new(area.x + 1, area.bottom() - 4 + k, area.width - 2, 1);
        let s = &self.stars[self.chosen];
        let c = &s.node.commit;
        let head = vec![Span::styled(format!("{} ", c.hash), bold(th.warn)), Span::raw(crate::peek::cut(&crate::peek::clean(&c.subject), area.width as usize - c.hash.len() - 4))];
        Paragraph::new(Line::from(head)).render(row(1), buf);
        let mut about = vec![Span::styled(if s.node.mine { "✦ you" } else { "• " }, Style::default().fg(self.color(self.chosen)))];
        if !s.node.mine {
            about.push(Span::raw(crate::peek::clean(&c.author)));
        }
        about.push(Span::styled(format!(" · {}", crate::board::ago(c.at)), faint()));
        if !c.refs.is_empty() {
            about.push(Span::styled(format!(" · {}", c.refs), Style::default().fg(th.branch)));
        }
        Paragraph::new(Line::from(about)).render(row(2), buf);
        stage::foot(area, buf, &[("← →", "before, after"), ("↑ ↓", "another branch"), ("⏎", "what it changed"), ("m", "your next one"), ("b", "the next name"), ("h", "the head"), ("y", "copy it"), ("q", "leave")]);
    }

    fn key(&mut self, key: KeyEvent) -> Next {
        let n = self.stars.len();
        if n == 0 {
            return Next::Leave(None);
        }
        // (older is a greater position)
        let find = |ok: &dyn Fn(&Star) -> bool| (1..n).map(|d| (self.chosen + d) % n).find(|&i| ok(&self.stars[i]));
        let here = &self.stars[self.chosen];
        match key.code {
            _ if stage::leaves(&key) => return Next::Leave(None),
            KeyCode::Left => {
                let to = here.parents.first().copied().unwrap_or((self.chosen + 1).min(n - 1));
                self.go(to);
            }
            KeyCode::Right => {
                let of = |first: bool| self.stars[..self.chosen].iter().rposition(|s| if first { s.parents.first() == Some(&self.chosen) } else { s.parents.contains(&self.chosen) });
                let to = of(true).or_else(|| of(false)).unwrap_or(self.chosen.saturating_sub(1));
                self.go(to);
            }
            KeyCode::Up | KeyCode::Down | KeyCode::Char('k' | 'j') => {
                let up = matches!(key.code, KeyCode::Up | KeyCode::Char('k'));
                // the nearest one that is seen higher (or lower)
                let (x, y) = self.drawn.iter().find(|d| d.2 == self.chosen).map_or((0, 0), |d| (i32::from(d.0), i32::from(d.1)));
                let to = self
                    .drawn
                    .iter()
                    .filter(|d| self.stars[d.2].lane != here.lane && if up { i32::from(d.1) < y } else { i32::from(d.1) > y })
                    .min_by_key(|d| (i32::from(d.0) - x).abs() + (i32::from(d.1) - y).abs() * 3)
                    .map(|d| d.2);
                if let Some(to) = to {
                    self.go(to);
                }
            }
            KeyCode::PageUp => self.go(self.chosen + 25),
            KeyCode::PageDown => self.go(self.chosen.saturating_sub(25)),
            KeyCode::Home => self.go(n - 1),
            KeyCode::End => self.go(0),
            KeyCode::Char('m') => {
                if let Some(to) = find(&|s| s.node.mine) {
                    self.go(to);
                }
            }
            KeyCode::Char('b') => {
                if let Some(to) = find(&|s| !s.node.commit.refs.is_empty()) {
                    self.go(to);
                }
            }
            KeyCode::Char('h') => {
                if let Some(to) = find(&|s| s.node.commit.refs.contains("HEAD")) {
                    self.go(to);
                }
            }
            KeyCode::Char('y') => return Next::Leave(Some(Out::Copy(here.node.commit.hash.clone()))),
            KeyCode::Enter => return Next::Leave(Some(Out::Commit(here.node.commit.hash.clone()))),
            _ => {}
        }
        Next::Stay
    }

    fn click(&mut self, x: u16, y: u16) {
        let far = |d: &&(u16, u16, usize)| d.0.abs_diff(x) + d.1.abs_diff(y) * 2;
        if let Some(d) = self.drawn.iter().min_by_key(far).filter(|d| far(d) < 8) {
            self.chosen = d.2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gitrepo::Commit;

    fn node(hash: &str, parents: &[&str], refs: &str, mine: bool) -> Node {
        Node { commit: Commit { hash: hash.into(), refs: refs.into(), subject: format!("about {hash}"), author: "Somebody".into(), at: 1, ..Commit::default() }, parents: parents.iter().map(|p| p.to_string()).collect(), mine }
    }

    /// ```text
    /// a ─ b ─ d ─ m(main)
    ///  └─ c ─────┘└ x(feature)
    /// ```
    fn view() -> View {
        View::new("brash".into(), vec![node("x", &["d"], "feature", false), node("m", &["d", "c"], "HEAD -> main, origin/main, tag: v1", true), node("d", &["b"], "", true), node("c", &["a"], "", false), node("b", &["a"], "", false), node("a", &[], "", true)])
    }

    #[test]
    fn a_branch_keeps_its_lane() {
        let v = view();
        let lane = |h: &str| v.stars.iter().find(|s| s.node.commit.hash == h).unwrap().lane;
        assert!(lane("d") == lane("b") && lane("c") != lane("d") && lane("m") != lane("x"));
        assert!(v.lanes <= 3);
        assert_eq!(v.stars[1].parents, [2, 3]);
        // (its father may not be among them)
        assert!(View::new(String::new(), vec![node("z", &["gone"], "", false)]).stars[0].parents.is_empty());
    }

    #[test]
    fn it_goes_from_star_to_star() {
        let mut v = view();
        let here = |v: &View| v.stars[v.chosen].node.commit.hash.clone();
        assert_eq!(here(&v), "m");
        for (w, h) in [(40, 12), (120, 40)] {
            let t = stage::drawn(&mut v, w, h);
            assert!(t.contains("★") && t.contains("✦ you") && t.contains("m about m") && t.contains("6 commits · 3 yours"), "{t}");
        }
        assert!(stage::drawn(&mut v, 120, 40).contains("main +1"));
        stage::press(&mut v, KeyCode::Left);
        assert_eq!(here(&v), "d");
        stage::press(&mut v, KeyCode::Right);
        assert!(["m", "x"].contains(&here(&v).as_str()));
        stage::press(&mut v, KeyCode::Home);
        assert_eq!(here(&v), "a");
        stage::press(&mut v, KeyCode::Char('h'));
        assert!(matches!(stage::press(&mut v, KeyCode::Enter), Next::Leave(Some(Out::Commit(h))) if h == "m"));
        stage::drawn(&mut v, 120, 40);
        let &(x, y, i) = v.drawn.iter().find(|d| d.2 == 3).unwrap();
        v.click(x, y);
        assert_eq!(v.chosen, i);
    }

    #[test]
    fn a_long_history_is_gone_through() {
        let all: Vec<Node> = (0..1000).map(|i| node(&format!("c{i}"), &[&format!("c{}", i + 1)], if i == 0 { "HEAD -> main" } else { "" }, i % 2 == 0)).collect();
        let mut v = View::new("long".into(), all);
        assert_eq!(v.lanes, 1);
        for key in [KeyCode::PageUp, KeyCode::Home, KeyCode::Right, KeyCode::End, KeyCode::Left] {
            stage::press(&mut v, key);
            stage::drawn(&mut v, 80, 24);
            assert!(v.drawn.iter().any(|d| d.2 == v.chosen), "{key:?}");
        }
    }
}
