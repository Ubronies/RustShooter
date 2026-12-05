//! Пометки на скриншоте: список фигур поверх неизменной базы. Отмена — снять последнюю фигуру.
use super::Tool;
use image::RgbaImage;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt { pub x: f32, pub y: f32 }

/// Цвет — 0xRRGGBB.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Arrow { a: Pt, b: Pt, w: f32, color: u32 },
    Line { a: Pt, b: Pt, w: f32, color: u32 },
    Pen { pts: Vec<Pt>, w: f32, color: u32 },
    /// Полупрозрачный, в 4 раза толще, плоские концы.
    Marker { pts: Vec<Pt>, w: f32, color: u32 },
    Rect { a: Pt, b: Pt, w: f32, color: u32 },
    Ellipse { a: Pt, b: Pt, w: f32, color: u32 },
    /// `at` — левый верхний угол строки, `size` — кегль в пикселях.
    Text { at: Pt, text: String, size: f32, color: u32 },
    /// Залитый круг радиуса `r` с белой цифрой.
    Number { at: Pt, n: u32, r: f32, color: u32 },
    Blur { a: Pt, b: Pt },
}

pub struct Doc { pub base: RgbaImage, pub shapes: Vec<Shape> }

impl Doc {
    pub fn new(base: RgbaImage) -> Doc { Doc { base, shapes: Vec::new() } }

    pub fn push(&mut self, s: Shape) { self.shapes.push(s); }

    pub fn undo(&mut self) -> bool { self.shapes.pop().is_some() }

    /// Рамку передвинули или растянули: новая база, пометки сдвигаются на (dx, dy) — на экране они остаются на месте.
    /// Вышедшие за рамку не теряются: вернёшь рамку — появятся снова.
    pub fn recrop(&mut self, base: RgbaImage, dx: f32, dy: f32) {
        self.base = base;
        let m = |p: &mut Pt| { p.x += dx; p.y += dy; };
        for s in &mut self.shapes {
            match s {
                Shape::Arrow { a, b, .. } | Shape::Line { a, b, .. } | Shape::Rect { a, b, .. } | Shape::Ellipse { a, b, .. } | Shape::Blur { a, b } => { m(a); m(b); }
                Shape::Pen { pts, .. } | Shape::Marker { pts, .. } => pts.iter_mut().for_each(m),
                Shape::Text { at, .. } | Shape::Number { at, .. } => m(at),
            }
        }
    }

    /// Следующий номер для кружка: на единицу больше самого большого (после отмены — пересчитывается сам).
    pub fn next_number(&self) -> u32 {
        self.shapes.iter().filter_map(|s| if let Shape::Number { n, .. } = s { Some(*n) } else { None }).max().unwrap_or(0) + 1
    }
}

/// Ползунок толщины 1–20 → размер для инструмента: кегль текста, радиус номера или толщина линии.
pub fn size_for(tool: Tool, thickness: u8) -> f32 {
    let t = thickness as f32;
    match tool {
        Tool::Text => 10.0 + 2.0 * t,
        Tool::Number => 8.0 + 2.0 * t,
        _ => t,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(w: u32, h: u32) -> Doc { Doc::new(image::RgbaImage::new(w, h)) }
    fn num(n: u32) -> Shape { Shape::Number { at: Pt { x: 10.0, y: 10.0 }, n, r: 12.0, color: 0xFF0000 } }

    #[test]
    fn numbers_increment_and_undo() {
        let mut d = doc(100, 100);
        assert_eq!(d.next_number(), 1);
        d.push(num(d.next_number()));
        d.push(num(d.next_number()));
        assert_eq!(d.next_number(), 3);
        assert!(d.undo());
        assert_eq!(d.next_number(), 2);
    }

    #[test]
    fn recrop_keeps_shapes_on_screen() {
        // рамку расширили на 30 влево и 20 вверх: пометки сдвигаются внутри кропа, на экране стоят на месте
        let mut d = doc(100, 100);
        d.push(Shape::Arrow { a: Pt { x: 1.0, y: 2.0 }, b: Pt { x: 5.0, y: 6.0 }, w: 4.0, color: 0 });
        d.push(Shape::Pen { pts: vec![Pt { x: 0.0, y: 0.0 }], w: 4.0, color: 0 });
        d.push(num(1));
        d.recrop(image::RgbaImage::new(130, 120), 30.0, 20.0);
        assert_eq!(d.base.width(), 130);
        assert_eq!(d.shapes[0], Shape::Arrow { a: Pt { x: 31.0, y: 22.0 }, b: Pt { x: 35.0, y: 26.0 }, w: 4.0, color: 0 });
        assert_eq!(d.shapes[1], Shape::Pen { pts: vec![Pt { x: 30.0, y: 20.0 }], w: 4.0, color: 0 });
        assert!(matches!(d.shapes[2], Shape::Number { at: Pt { x: 40.0, y: 30.0 }, .. }));
    }

    #[test]
    fn undo_empty_is_false() { assert!(!doc(10, 10).undo()); }

    #[test]
    fn size_for_tools() {
        assert_eq!(size_for(Tool::Text, 4), 18.0);
        assert_eq!(size_for(Tool::Number, 4), 16.0);
        assert_eq!(size_for(Tool::Arrow, 4), 4.0);
    }
}
