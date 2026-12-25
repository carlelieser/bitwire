//! Where the standalone add window goes: centered on the display the pointer
//! is on.

/// Position and size in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}

impl Display {
    fn contains(&self, x: f64, y: f64) -> bool {
        let (left, top) = (f64::from(self.x), f64::from(self.y));
        x >= left && y >= top && x < left + f64::from(self.width) && y < top + f64::from(self.height)
    }
}

pub fn display_at(displays: &[Display], x: f64, y: f64) -> Option<&Display> {
    displays.iter().find(|display| display.contains(x, y))
}

/// `width` and `height` are logical points; the result is in physical pixels.
#[allow(clippy::cast_possible_truncation)]
pub fn centered(display: &Display, width: f64, height: f64) -> (i32, i32) {
    let across = (f64::from(display.width) - width * display.scale) / 2.0;
    let down = (f64::from(display.height) - height * display.scale) / 2.0;
    (display.x + across.round() as i32, display.y + down.round() as i32)
}
