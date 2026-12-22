//! The bar that breathes (`bar_mood`): the color of its lines leans, very slowly, to how things are: how busy the machine is, the
//! hour, whether something has just failed.

use std::time::Duration;

use ratatui::style::Color;

use crate::app::App;
use crate::extras::Mood;

/// One breath, and in how many steps (the screen is written only when one of them changes).
const BREATH: u64 = 9000;
const STEPS: f32 = 6.0;
/// How long a failure is noticed.
const SORRY: Duration = Duration::from_secs(45);
/// Nothing moves after this long without touching anything.
const ASLEEP: Duration = Duration::from_secs(180);

/// The color of the hour, and how much of it: cold at night, warm when the sun rises and sets, nothing at noon.
fn of_the_hour(h: f32) -> (Color, f32) {
    let near = |at: f32, wide: f32| {
        let d = (h - at).abs();
        (1.0 - d.min(24.0 - d) / wide).max(0.0)
    };
    let (dawn, dusk, night) = (near(7.5, 2.0), near(20.0, 2.5), near(1.5, 5.0));
    if night > dawn.max(dusk) {
        (Color::Rgb(70, 90, 200), night.sqrt() * 0.6)
    } else if dawn > dusk {
        (Color::Rgb(255, 170, 120), dawn * 0.6)
    } else {
        (Color::Rgb(255, 120, 90), dusk * 0.6)
    }
}

/// `load`: that of each processor.
fn lean(mood: Mood, load: Option<f32>, hour: f32, sorry: Option<f32>) -> Option<(Color, f32)> {
    let th = crate::theme::colors();
    let rgb = |c| crate::look::rgb_of(c).unwrap_or(c);
    let all = mood == Mood::All;
    if let Some(s) = sorry.filter(|_| all || mood == Mood::Result) {
        return Some((rgb(th.error), 0.8 * s));
    }
    // (up to half of what it can do, it is at ease)
    let busy = load.map_or(0.0, |l| ((l - 0.5) / 0.5).clamp(0.0, 1.0));
    if (all || mood == Mood::Load) && busy > 0.05 {
        return Some((rgb(th.warn), 0.2 + 0.6 * busy));
    }
    (all || mood == Mood::Hour).then(|| of_the_hour(hour)).filter(|m| m.1 > 0.05)
}

fn since_start() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

impl App {
    /// To what color the lines of the bar lean now, and how much, in steps.
    pub fn mood(&self) -> Option<(Color, f32)> {
        let mood = self.config.extras.mood;
        if mood == Mood::Off || !self.config.animations {
            return None;
        }
        let mut last = [0f64; 1];
        // SAFETY: room for the one number that is asked for
        let known = unsafe { libc::getloadavg(last.as_mut_ptr(), 1) } == 1;
        let load = known.then(|| last[0] as f32 / crate::sysinfo::cpu_count().max(1) as f32);
        let hour = || {
            let t = crate::prompt::strftime("%H %M");
            let (h, m) = t.split_once(' ')?;
            Some(h.parse::<f32>().ok()? + m.parse::<f32>().ok()? / 60.0)
        };
        let since = self.failed_at.map(|t| t.elapsed()).filter(|e| *e < SORRY);
        let sorry = since.map(|e| 1.0 - e.as_secs_f32() / SORRY.as_secs_f32());
        let (color, much) = lean(mood, load, hour().unwrap_or(12.0), sorry)?;
        // between seven tenths and all of it; still when nobody looks
        let still = !self.focused || self.last_activity.elapsed() > ASLEEP;
        let phase = if still { 0.5 } else { (since_start() % BREATH) as f32 / BREATH as f32 };
        let wave = (1.0 - (phase * std::f32::consts::TAU).cos()) / 2.0;
        let much = much * (0.7 + 0.3 * (wave * STEPS).round() / STEPS);
        Some((color, (much * 40.0).round() / 40.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_matters_more_goes_first() {
        let th = crate::theme::colors();
        let rgb = |c| crate::look::rgb_of(c).unwrap_or(c);
        assert_eq!(lean(Mood::All, Some(2.0), 1.5, Some(1.0)).unwrap().0, rgb(th.error));
        assert_eq!(lean(Mood::All, Some(2.0), 1.5, None).unwrap().0, rgb(th.warn));
        assert_eq!(lean(Mood::Hour, Some(2.0), 13.0, Some(1.0)), None);
        assert_eq!(lean(Mood::Load, Some(0.2), 1.5, Some(1.0)), None);
        assert!(lean(Mood::Load, Some(0.6), 0.0, None).unwrap().1 < lean(Mood::Load, Some(1.0), 0.0, None).unwrap().1);
    }

    #[test]
    fn the_hours_have_their_color() {
        let blue = |h| matches!(of_the_hour(h), (Color::Rgb(70, ..), m) if m > 0.3);
        assert!(blue(0.0) && blue(3.0) && blue(23.5) && !blue(7.5) && !blue(20.0));
        assert!(of_the_hour(13.0).1 < 0.05 && of_the_hour(7.5).1 > 0.5 && of_the_hour(20.0).1 > 0.5);
    }
}
