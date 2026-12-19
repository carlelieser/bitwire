//! The tray icons, drawn here so every state shares one set of shapes and
//! follows the platform's color.

use super::face::Glyph;

/// Pixels per side: twice the menu bar's 22 points.
pub const SIZE: u32 = 44;
/// The shapes are laid out on a grid this wide.
const GRID: f32 = 24.0;
const STROKE: f32 = 2.2;

type Point = (f32, f32);
type Line = (Point, Point);

const TRAY: [Line; 3] = [
    ((3.5, 15.0), (3.5, 20.5)),
    ((3.5, 20.5), (20.5, 20.5)),
    ((20.5, 20.5), (20.5, 15.0)),
];
const ARROW: [Line; 3] = [
    ((12.0, 3.5), (12.0, 15.0)),
    ((7.0, 10.0), (12.0, 15.0)),
    ((17.0, 10.0), (12.0, 15.0)),
];
const SMALL_ARROW: [Line; 3] = [
    ((12.0, 7.0), (12.0, 16.5)),
    ((8.0, 12.5), (12.0, 16.5)),
    ((16.0, 12.5), (12.0, 16.5)),
];
const BARS: [Line; 2] = [((9.5, 8.5), (9.5, 15.5)), ((14.5, 8.5), (14.5, 15.5))];
const SLASH: [Line; 1] = [((3.5, 3.5), (20.5, 20.5))];
const DISC: (Point, f32) = ((12.0, 12.0), 10.0);
const DOT: (Point, f32) = ((19.5, 4.5), 4.0);
/// Clear space around the dot.
const GAP: f32 = 1.8;
/// How wide the slash clears the icon: enough to take the arrow's parallel
/// side with it.
const CUT: f32 = 7.0;

/// The icon as RGBA rows in one `color`, with a dot for failures.
pub fn draw(glyph: Glyph, has_dot: bool, color: [u8; 3]) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let at = (grid(x), grid(y));
            let alpha = if has_dot {
                with_dot(ink(glyph, at), at)
            } else {
                ink(glyph, at)
            };
            pixels.extend(color);
            pixels.push(opacity(alpha));
        }
    }
    pixels
}

#[allow(clippy::cast_precision_loss)]
fn grid(pixel: u32) -> f32 {
    (pixel as f32 + 0.5) * GRID / SIZE as f32
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn opacity(alpha: f32) -> u8 {
    (alpha * 255.0).round() as u8
}

fn ink(glyph: Glyph, at: Point) -> f32 {
    let resting = || strokes(&TRAY, STROKE, at).max(strokes(&ARROW, STROKE, at));
    match glyph {
        Glyph::Idle => resting(),
        Glyph::Downloading => disc(DISC, at).min(1.0 - strokes(&SMALL_ARROW, STROKE, at)),
        Glyph::Paused => disc(DISC, at).min(1.0 - strokes(&BARS, STROKE * 1.2, at)),
        Glyph::Disconnected => {
            let around = strokes(&SLASH, CUT, at);
            resting().min(1.0 - around).max(strokes(&SLASH, STROKE, at))
        }
    }
}

fn with_dot(ink: f32, at: Point) -> f32 {
    let (center, radius) = DOT;
    ink.min(1.0 - disc((center, radius + GAP), at)).max(disc(DOT, at))
}

/// 1 inside, 0 outside, and between them over one pixel at the edge.
fn cover(distance_inside: f32) -> f32 {
    (distance_inside * SIZE as f32 / GRID + 0.5).clamp(0.0, 1.0)
}

fn disc((center, radius): (Point, f32), at: Point) -> f32 {
    cover(radius - (at.0 - center.0).hypot(at.1 - center.1))
}

fn strokes(lines: &[Line], width: f32, at: Point) -> f32 {
    let nearest = lines
        .iter()
        .map(|line| distance(*line, at))
        .fold(f32::MAX, f32::min);
    cover(width / 2.0 - nearest)
}

fn distance((from, to): Line, at: Point) -> f32 {
    let along = (to.0 - from.0, to.1 - from.1);
    let length = along.0.mul_add(along.0, along.1 * along.1);
    let share = ((at.0 - from.0) * along.0 + (at.1 - from.1) * along.1) / length;
    let share = share.clamp(0.0, 1.0);
    let nearest = (from.0 + along.0 * share, from.1 + along.1 * share);
    (at.0 - nearest.0).hypot(at.1 - nearest.1)
}

/// A plain disc, which marks the Windows taskbar button.
#[cfg(any(windows, test))]
pub fn dot(color: [u8; 3]) -> Vec<u8> {
    let at = |x, y| (grid(x), grid(y));
    let alphas = (0..SIZE).flat_map(|y| (0..SIZE).map(move |x| disc(DISC, at(x, y))));
    alphas
        .flat_map(|alpha| [color[0], color[1], color[2], opacity(alpha)])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Glyph, SIZE, dot, draw};

    const ALL: [Glyph; 4] = [
        Glyph::Idle,
        Glyph::Downloading,
        Glyph::Paused,
        Glyph::Disconnected,
    ];

    fn alpha(pixels: &[u8], x: u32, y: u32) -> u8 {
        pixels[((y * SIZE + x) * 4 + 3) as usize]
    }

    #[test]
    fn every_state_looks_different() {
        let icons: Vec<_> = ALL
            .iter()
            .flat_map(|glyph| [false, true].map(|has_dot| draw(*glyph, has_dot, [0; 3])))
            .collect();
        for (index, icon) in icons.iter().enumerate() {
            assert_eq!(icon.len(), (SIZE * SIZE * 4) as usize);
            assert!(!icons[index + 1..].contains(icon));
        }
    }

    #[test]
    fn the_dot_stands_clear_of_the_icon() {
        let icon = draw(Glyph::Downloading, true, [1, 2, 3]);

        assert_eq!(&icon[..3], [1, 2, 3]);
        assert_eq!(alpha(&icon, 35, 8), 255, "in the dot");
        assert_eq!(alpha(&icon, 28, 12), 0, "beside it");
        assert_eq!(alpha(&dot([0; 3]), 22, 22), 255);
    }
}
