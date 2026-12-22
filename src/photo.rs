//! A theme from a photo: its main colors, made to go together and to be read over the background of the terminal.

use image::RgbImage;

/// A color as the eye sees it (OKLab): how light it is, and how green or red, blue or yellow.
type Lab = [f32; 3];

pub fn lab(rgb: u32) -> Lab {
    let c = [16, 8, 0].map(|s| {
        let v = ((rgb >> s) & 255) as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    });
    let m = |a: f32, b: f32, d: f32| (a * c[0] + b * c[1] + d * c[2]).cbrt();
    let (l, m, s) = (m(0.412_221_46, 0.536_332_55, 0.051_445_995), m(0.211_903_5, 0.680_699_5, 0.107_396_96), m(0.088_302_46, 0.281_718_85, 0.629_978_7));
    [0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s, 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s]
}

pub fn rgb(c: Lab) -> u32 {
    let l = (c[0] + 0.396_337_78 * c[1] + 0.215_803_76 * c[2]).powi(3);
    let m = (c[0] - 0.105_561_346 * c[1] - 0.063_854_17 * c[2]).powi(3);
    let s = (c[0] - 0.089_484_18 * c[1] - 1.291_485_5 * c[2]).powi(3);
    let byte = |v: f32| {
        let v = v.clamp(0.0, 1.0);
        ((if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }) * 255.0).round() as u32
    };
    byte(4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s) << 16 | byte(-1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s) << 8 | byte(-0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s)
}

/// Its hue in degrees and how much of it there is.
fn hue(c: Lab) -> (f32, f32) {
    (c[2].atan2(c[1]).to_degrees().rem_euclid(360.0), c[1].hypot(c[2]))
}

fn of(light: f32, much: f32, hue: f32) -> Lab {
    let (s, c) = hue.to_radians().sin_cos();
    [light, much * c, much * s]
}

fn apart(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// How well one is read over the other, from 1 to 21, as WCAG counts it.
pub fn contrast(a: u32, b: u32) -> f32 {
    let of = |rgb: u32| {
        let c = [16, 8, 0].map(|s| {
            let v = ((rgb >> s) & 255) as f32 / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        });
        0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2] + 0.05
    };
    let (a, b) = (of(a), of(b));
    a.max(b) / a.min(b)
}

/// The same hue as light (or as dark) as it has to be to be read over `back`.
fn readable(c: Lab, back: u32, least: f32) -> u32 {
    let step = if lab(back)[0] < 0.5 { 0.01 } else { -0.01 };
    let mut c = c;
    // (a color that does not exist on a screen would come out of another hue)
    let fit = |c: Lab| {
        let mut c = c;
        for _ in 0..40 {
            let back = lab(rgb(c));
            if (0..3).all(|i| (back[i] - c[i]).abs() < 0.012) {
                break;
            }
            c = [c[0], c[1] * 0.94, c[2] * 0.94];
        }
        rgb(c)
    };
    while contrast(fit(c), back) < least && (0.02..0.99).contains(&c[0]) {
        c[0] += step;
    }
    fit(c)
}

/// The colors there are, with how much of the photo each takes (k-means; always the same for the same photo).
fn clusters(dots: &[Lab]) -> Vec<(Lab, f32)> {
    const K: usize = 9;
    let far = |a: &Lab, b: &Lab| (a[0] - b[0]).powi(2) * 0.5 + (a[1] - b[1]).powi(2) * 2.0 + (a[2] - b[2]).powi(2) * 2.0;
    let Some(first) = dots.first() else { return Vec::new() };
    let mut mid = vec![*first];
    // each one begins at the dot that is furthest from the ones before
    let mut least: Vec<f32> = dots.iter().map(|d| far(d, first)).collect();
    while mid.len() < K {
        let Some(i) = (0..dots.len()).max_by(|&a, &b| least[a].total_cmp(&least[b])).filter(|&i| least[i] > 1e-5) else { break };
        mid.push(dots[i]);
        least.iter_mut().zip(dots).for_each(|(l, d)| *l = l.min(far(d, &dots[i])));
    }
    let mut count = vec![0usize; mid.len()];
    for _ in 0..12 {
        let mut sum = vec![[0f32; 3]; mid.len()];
        count.fill(0);
        for d in dots {
            let k = (0..mid.len()).min_by(|&a, &b| far(d, &mid[a]).total_cmp(&far(d, &mid[b]))).unwrap_or(0);
            count[k] += 1;
            (0..3).for_each(|i| sum[k][i] += d[i]);
        }
        for k in 0..mid.len() {
            if count[k] > 0 {
                mid[k] = sum[k].map(|s| s / count[k] as f32);
            }
        }
    }
    mid.into_iter().zip(count).map(|(m, c)| (m, c as f32 / dots.len() as f32)).filter(|m| m.1 > 0.002).collect()
}

/// The eight colors of a theme (accent, path, branch, success, error, warn, muted, text) for a terminal with this background.
pub fn palette(img: &RgbImage, back: u32) -> [u32; 8] {
    let dots: Vec<Lab> = img.pixels().map(|p| lab(u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2]))).collect();
    let mut found = clusters(&dots);
    // what is seen: strong colors first, though they are few
    let weight = |c: &(Lab, f32)| hue(c.0).1 * c.1.powf(0.35);
    found.sort_by(|a, b| weight(b).total_cmp(&weight(a)));
    let dark = lab(back)[0] < 0.5;
    let light = if dark { 0.76 } else { 0.50 };
    let main = found.first().map_or((0.0, 0.0), |c| hue(c.0));
    // (a photo in black and white: a breath of color, and what tells them apart is how light they are)
    let gray = main.1 < 0.025;
    let much = |c: f32| if gray { 0.015 } else { c.clamp(0.07, 0.17) };
    let mut hues = vec![main];
    for c in &found {
        let (h, m) = hue(c.0);
        if hues.len() < 3 && m > 0.03 && hues.iter().all(|x| apart(x.0, h) > 28.0) {
            hues.push((h, m));
        }
    }
    // those that are missing are its neighbors
    for turn in [40.0, -40.0, 80.0] {
        let h = (main.0 + turn).rem_euclid(360.0);
        if hues.len() < 3 && hues.iter().all(|x| apart(x.0, h) > 20.0) {
            hues.push((h, main.1 * 0.8));
        }
    }
    let shift = |i: usize| if gray { [0.10, -0.02, -0.12][i] * if dark { 1.0 } else { -1.0 } } else { [0.0, 0.03, -0.02][i] };
    let own = [0, 1, 2].map(|i| readable(of(light + shift(i), much(hues[i].1), hues[i].0), back, 4.5));
    // good, bad and careful are what they always are: in the shade of the photo, if it has one of them
    let means = |hue_of: f32, wide: f32| {
        let near = found.iter().map(|c| hue(c.0)).filter(|h| h.1 > 0.05 && apart(h.0, hue_of) < wide).min_by(|a, b| apart(a.0, hue_of).total_cmp(&apart(b.0, hue_of)));
        let (h, m) = near.unwrap_or((hue_of, 0.13));
        readable(of(light, m.clamp(0.11, 0.17), h), back, 4.5)
    };
    let tint = if gray { 0.004 } else { 0.018 };
    let muted = readable(of(if dark { 0.55 } else { 0.62 }, tint * 1.6, main.0), back, 3.0);
    let text = readable(of(if dark { 0.91 } else { 0.28 }, tint, main.0), back, 9.0);
    [own[0], own[1], own[2], means(145.0, 25.0), means(25.0, 14.0), means(75.0, 18.0), muted, text]
}

/// The photo, small: enough to know its colors.
pub fn read(path: &std::path::Path) -> Result<RgbImage, String> {
    let bad = |_| "it is not an image that can be read (png, jpg, gif, webp or bmp)".to_string();
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > 100 << 20 {
        return Err("it is not a photo, or it is too big".into());
    }
    let mut reader = image::ImageReader::open(path).map_err(|e| e.to_string())?.with_guessed_format().map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(512 << 20);
    reader.limits(limits);
    let img = reader.decode().map_err(bad)?;
    // (what is not there, in a png, is not a color of it)
    let small = img.thumbnail(110, 110).to_rgba8();
    let seen: Vec<u8> = small.pixels().filter(|p| p[3] > 128).flat_map(|p| [p[0], p[1], p[2]]).collect();
    let n = (seen.len() / 3) as u32;
    RgbImage::from_raw(n, 1, seen).filter(|_| n > 0).ok_or_else(|| "there is nothing to see in it".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NIGHT: u32 = 0x18181c;
    const DAY: u32 = 0xfafafa;

    fn photo(bands: &[u32]) -> RgbImage {
        RgbImage::from_fn(60, 60, |x, y| {
            let c = bands[(y as usize * bands.len()) / 60];
            let d = (x % 5) as i32 - 2;
            image::Rgb([16, 8, 0].map(|s| (((c >> s) & 255) as i32 + d).clamp(0, 255) as u8))
        })
    }

    #[test]
    fn the_colors_go_and_come_back() {
        for c in [0x000000, 0xffffff, 0xff0000, 0x12a4f0, 0x7f7f7f] {
            let back = rgb(lab(c));
            assert!([16, 8, 0].iter().all(|s| ((back >> s) & 255).abs_diff((c >> s) & 255) <= 1), "{c:06x} {back:06x}");
        }
        assert!((contrast(0, 0xffffff) - 21.0).abs() < 0.1);
    }

    #[test]
    fn all_of_it_is_read_over_the_background() {
        for bands in [&[0x1a2a5c, 0xe08040, 0xf0c060][..], &[0x101010, 0x808080, 0xf0f0f0], &[0xff0000], &[0x003000, 0x205020, 0x80a060], &[0xffff00, 0xffffff]] {
            for back in [NIGHT, DAY] {
                let p = palette(&photo(bands), back);
                for (i, c) in p.iter().enumerate() {
                    let least = if i == 6 { 3.0 } else { 4.5 };
                    assert!(contrast(*c, back) >= least, "{bands:x?} {i}: {c:06x} over {back:06x} is {}", contrast(*c, back));
                }
                // and what is good is told from what is bad
                assert!(apart(hue(lab(p[3])).0, 145.0) < 35.0 && apart(hue(lab(p[4])).0, 25.0) < 25.0, "{bands:x?} {p:x?}");
                assert!(p[0] != p[1] && p[1] != p[2] && p[0] != p[2]);
            }
        }
    }

    #[test]
    fn they_are_the_ones_of_the_photo() {
        // a sunset: orange and blue
        let p = palette(&photo(&[0x1a2a6c, 0x1a2a6c, 0xe07030, 0x20303c]), NIGHT);
        let hues: Vec<f32> = p[..3].iter().map(|c| hue(lab(*c)).0).collect();
        assert!(hues.iter().any(|h| apart(*h, hue(lab(0xe07030)).0) < 12.0) && hues.iter().any(|h| apart(*h, hue(lab(0x1a2a6c)).0) < 15.0), "{hues:?}");
        assert_eq!(p, palette(&photo(&[0x1a2a6c, 0x1a2a6c, 0xe07030, 0x20303c]), NIGHT));
    }
}
