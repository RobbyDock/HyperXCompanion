//! Line symbols like the ones on macOS.

use tiny_skia::Color;

use super::canvas::{Canvas, Rect};

const LINE: f32 = 1.2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Symbol {
    Ear,
    Microphone,
    Waveform,
    Moon,
    Filter,
    Surround,
    Speaker,
    SpeakerOff,
    Equalizer,
    Command,
}

/// 16 by 16 units.
pub fn draw_symbol(canvas: &mut Canvas, symbol: Symbol, (x, y): (f32, f32), color: Color) {
    let line = |canvas: &mut Canvas, points: &[(f32, f32)]| {
        let points: Vec<(f32, f32)> = points.iter().map(|(px, py)| (x + px, y + py)).collect();
        canvas.stroke_line(&points, LINE, color);
    };
    let center = |px: f32, py: f32| (x + px, y + py);
    match symbol {
        Symbol::Ear => {
            line(canvas, &[(11.5, 9.0), (10.0, 11.5), (9.5, 13.0)]);
            line(canvas, &[(6.5, 8.5), (8.0, 8.5), (9.0, 7.5)]);
            canvas.stroke_arc(center(7.75, 6.25), 4.5, (-90.0, 215.0), LINE, color);
            canvas.stroke_arc(center(7.5, 12.5), 2.0, (80.0, 140.0), LINE, color);
            canvas.stroke_arc(center(7.75, 6.25), 2.0, (-90.0, 215.0), LINE, color);
        }
        Symbol::Microphone => {
            line(canvas, &[(8.0, 12.0), (8.0, 14.5)]);
            line(canvas, &[(5.5, 14.5), (10.5, 14.5)]);
            canvas.stroke_arc(center(8.0, 7.5), 4.5, (90.0, 180.0), LINE, color);
            let body = Rect::new(x + 5.75, y + 1.5, 4.5, 8.5);
            canvas.stroke_round_rect(body, 2.25, LINE, color);
        }
        Symbol::Waveform => {
            for (px, half) in [
                (1.5, 1.0),
                (4.1, 3.5),
                (6.7, 6.0),
                (9.3, 3.0),
                (11.9, 5.0),
                (14.5, 1.5),
            ] {
                line(canvas, &[(px, 8.0 - half), (px, 8.0 + half)]);
            }
        }
        Symbol::Moon => {
            canvas.stroke_arc(center(8.0, 8.0), 5.75, (75.0, 285.0), LINE, color);
            canvas.stroke_arc(center(11.2, 4.8), 4.5, (134.0, 182.0), LINE, color);
        }
        Symbol::Filter => {
            for (half, py) in [(6.0, 4.0), (4.0, 8.0), (1.5, 12.0)] {
                line(canvas, &[(8.0 - half, py), (8.0 + half, py)]);
            }
        }
        Symbol::Surround => {
            for (radius, start) in [(3.5, 45.0), (6.5, 45.0), (3.5, 225.0), (6.5, 225.0)] {
                canvas.stroke_arc(center(8.0, 8.0), radius, (start, 90.0), LINE, color);
            }
            canvas.fill_circle(x + 8.0, y + 8.0, 1.25, color);
        }
        Symbol::Speaker | Symbol::SpeakerOff => {
            line(
                canvas,
                &[
                    (2.0, 6.25),
                    (4.25, 6.25),
                    (7.5, 3.5),
                    (7.5, 12.5),
                    (4.25, 9.75),
                    (2.0, 9.75),
                    (2.0, 6.25),
                ],
            );
            if symbol == Symbol::SpeakerOff {
                line(canvas, &[(10.0, 6.0), (14.0, 10.0)]);
                line(canvas, &[(14.0, 6.0), (10.0, 10.0)]);
            } else {
                canvas.stroke_arc(center(7.5, 8.0), 3.0, (50.0, 80.0), LINE, color);
                canvas.stroke_arc(center(7.5, 8.0), 5.75, (50.0, 80.0), LINE, color);
            }
        }
        Symbol::Equalizer => {
            for (px, knob) in [(3.0, 10.0), (8.0, 5.0), (13.0, 8.5)] {
                line(canvas, &[(px, 2.0), (px, 14.0)]);
                canvas.fill_circle(x + px, y + knob, 2.0, color);
            }
        }
        Symbol::Command => {
            const LOOP: f32 = 1.75;
            let (low, high) = (5.75, 10.25);
            line(
                canvas,
                &[
                    (low, low),
                    (high, low),
                    (high, high),
                    (low, high),
                    (low, low),
                ],
            );
            for (px, py, start) in [
                (low - LOOP, low - LOOP, 180.0),
                (high + LOOP, low - LOOP, 270.0),
                (high + LOOP, high + LOOP, 0.0),
                (low - LOOP, high + LOOP, 90.0),
            ] {
                canvas.stroke_arc(center(px, py), LOOP, (start, 270.0), LINE, color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Symbol; 10] = [
        Symbol::Ear,
        Symbol::Microphone,
        Symbol::Waveform,
        Symbol::Moon,
        Symbol::Filter,
        Symbol::Surround,
        Symbol::Speaker,
        Symbol::SpeakerOff,
        Symbol::Equalizer,
        Symbol::Command,
    ];

    #[test]
    fn symbols_differ_and_stay_in_their_square() {
        let drawings = ALL.map(|symbol| {
            let mut canvas = Canvas::new(20.0, 20.0, 1.0);
            draw_symbol(&mut canvas, symbol, (2.0, 2.0), Color::WHITE);
            let alpha = |x, y| canvas.pixmap.pixel(x, y).unwrap().alpha();
            for edge in 0..20 {
                let edges = [
                    alpha(edge, 0),
                    alpha(edge, 19),
                    alpha(0, edge),
                    alpha(19, edge),
                ];
                assert_eq!(edges, [0; 4], "{symbol:?}");
            }
            canvas.pixmap.data().to_vec()
        });
        for (index, drawing) in drawings.iter().enumerate() {
            assert!(drawing.iter().any(|byte| *byte > 0));
            assert!(!drawings[..index].contains(drawing), "{:?}", ALL[index]);
        }
    }
}
