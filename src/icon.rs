use tray_icon::Icon;

pub const W: usize = 44;
const H: usize = 36;
/// Half the stroke width, in pixels. The canvas shows at half size, so 1.8 gives a 1.8 pt line.
pub const R: f32 = 1.8;

pub const BEAT: &[(f32, f32)] = &[
    (4.0, 19.0),
    (10.5, 19.0),
    (14.5, 24.0),
    (20.5, 5.5),
    (27.0, 30.5),
    (31.5, 19.0),
    (40.0, 19.0),
];
pub const REST: &[(f32, f32)] = &[
    (4.0, 19.0),
    (15.0, 19.0),
    (17.5, 21.5),
    (21.5, 12.5),
    (25.5, 24.0),
    (28.5, 19.0),
    (40.0, 19.0),
];

/// A pulse line: a racing heartbeat on caffeine while heartbii holds the Mac awake, a small
/// resting beat when the Mac may sleep. Alpha only, so macOS tints it for the menu bar.
pub fn icon(awake: bool) -> Icon {
    Icon::from_rgba(rgba(awake), W as u32, H as u32).expect("buffer matches icon size")
}

fn rgba(awake: bool) -> Vec<u8> {
    let line = if awake { BEAT } else { REST };
    let mut out = Vec::with_capacity(W * H * 4);
    for y in 0..H {
        for x in 0..W {
            // 4x4 samples per pixel for smooth edges.
            let hits = (0..16)
                .filter(|i| {
                    let p = (
                        x as f32 + ((i % 4) as f32 + 0.5) / 4.0,
                        y as f32 + ((i / 4) as f32 + 0.5) / 4.0,
                    );
                    line.windows(2).any(|s| distance(p, s[0], s[1]) <= R)
                })
                .count();
            out.extend([0, 0, 0, (hits * 255 / 16) as u8]);
        }
    }
    out
}

/// Distance from point `p` to the line segment `a`-`b`.
fn distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    ((p.0 - a.0 - t * dx).powi(2) + (p.1 - a.1 - t * dy).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_states_differ_and_fit_the_canvas() {
        let (awake, idle) = (rgba(true), rgba(false));
        assert_eq!(awake.len(), W * H * 4);
        assert_ne!(awake, idle);
        for image in [&awake, &idle] {
            let alpha = |x: usize, y: usize| image[(y * W + x) * 4 + 3];
            assert!(
                (0..W).all(|x| alpha(x, 0) == 0 && alpha(x, H - 1) == 0),
                "touches top or bottom"
            );
            assert!(
                (0..H).all(|y| alpha(0, y) == 0 && alpha(W - 1, y) == 0),
                "touches a side"
            );
            assert!(image.chunks(4).any(|p| p[3] == 255));
            // Shown with `cargo test icon -- --nocapture`.
            for y in (0..H).step_by(2) {
                println!(
                    "{}",
                    (0..W)
                        .map(|x| if alpha(x, y) > 127 { '#' } else { '.' })
                        .collect::<String>()
                );
            }
        }
    }
}
