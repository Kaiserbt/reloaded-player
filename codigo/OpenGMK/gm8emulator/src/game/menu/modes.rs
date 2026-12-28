//! Pieces of "Modos de juego" (mods since v10.45) that the window of panel.rs uses: the switch, a thick
//! line, text in several lines and the bar of an egg.

use super::*;

const LINE: i32 = rgb(120, 170, 220);
const FADED: i32 = rgb(140, 160, 190);
const SWITCH_OFF: i32 = rgb(10, 18, 32);
const SWITCH_ON: i32 = rgb(110, 200, 170);
const EGG_BAR: i32 = rgb(230, 170, 110);
const EGG_READY: i32 = rgb(110, 200, 170);

impl Game {
    pub(super) fn mode_switch(&mut self, x: f64, y: f64, on: bool, dim: bool) {
        // off is grey blue; a sleeping one that is off stays dark so that its knob is seen
        let back = if on { SWITCH_ON } else if dim { SWITCH_OFF } else { FADED };
        self.panel(x, y - 4.5, 22.0, 9.0, 4.5, back, if dim { FADED } else { LINE }, 0.8);
        let knob = if on { x + 17.0 } else { x + 5.0 };
        self.ring(knob, y, 3.2, 0.0, if dim { FADED } else { TEXT });
        let tone = if dim { FADED } else { TEXT };
        if on {
            self.mode_stroke((x + 4.5, y), (x + 6.6, y + 2.0), 0.9, tone);
            self.mode_stroke((x + 6.6, y + 2.0), (x + 10.2, y - 2.2), 0.9, tone);
        } else {
            self.mode_stroke((x + 13.4, y - 1.9), (x + 17.2, y + 1.9), 0.9, tone);
            self.mode_stroke((x + 17.2, y - 1.9), (x + 13.4, y + 1.9), 0.9, tone);
        }
    }

    /// A thick line.
    pub(super) fn mode_stroke(&mut self, from: (f64, f64), to: (f64, f64), thick: f64, colour: i32) {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let long = (dx * dx + dy * dy).sqrt().max(0.01);
        let (nx, ny) = (-dy / long * thick / 2.0, dx / long * thick / 2.0);
        let corners = [(from.0 + nx, from.1 + ny), (to.0 + nx, to.1 + ny), (to.0 - nx, to.1 - ny), (from.0 - nx, from.1 - ny)];
        self.triangle([corners[0], corners[1], corners[2]], colour);
        self.triangle([corners[0], corners[2], corners[3]], colour);
    }

    /// Text in as many lines as it needs, `#` starts another one.
    pub(super) fn mode_lines(&mut self, text: &gml::String, width: f64, size: f64) -> Vec<gml::String> {
        let mut lines = Vec::new();
        for part in text.as_ref().split(|b| *b == b'#') {
            let mut current: Vec<u8> = Vec::new();
            for word in part.split(|b| *b == b' ') {
                let mut longer = current.clone();
                if !longer.is_empty() {
                    longer.push(b' ');
                }
                longer.extend_from_slice(word);
                if !current.is_empty() && f64::from(self.text_width(longer.as_slice().into(), FONT_SMALL)) * size > width {
                    lines.push(current.as_slice().into());
                    current = word.to_vec();
                } else {
                    current = longer;
                }
            }
            lines.push(current.as_slice().into());
        }
        lines
    }

    /// How far an egg is, from 0 to 99.
    pub(super) fn egg_bar(&mut self, x: f64, y: f64, w: f64, h: f64, percent: i32) {
        self.panel(x, y, w, h, h / 2.0, SWITCH_OFF, LINE, 0.6);
        let full = (w - 2.0) * f64::from(percent.clamp(0, 100)) / 100.0;
        if full > 0.0 {
            let tone = if percent >= 80 { EGG_READY } else { EGG_BAR };
            self.box_shape(x + 1.0, y + 1.0, full.max(h - 2.0), h - 2.0, (h - 2.0) / 2.0, tone);
        }
    }
}
