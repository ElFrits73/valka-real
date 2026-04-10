//! Document annotations — highlights, notes, ink, shapes.

#[derive(Debug, Clone)]
pub enum AnnotationKind {
    Highlight { color: u32 },
    Underline { color: u32 },
    Strikethrough { color: u32 },
    Note { text: String },
    Ink  { points: Vec<[f32;2]>, color: u32, width: f32 },
}

#[derive(Debug, Clone)]
pub struct Annotation {
    pub page:    usize,
    pub rect:    [f32; 4],  // [x0,y0,x1,y1] normalised 0.0–1.0
    pub kind:    AnnotationKind,
    pub author:  String,
    pub created: u64,       // Unix timestamp
}

impl Annotation {
    pub fn highlight(page: usize, rect: [f32;4], color: u32) -> Self {
        Annotation { page, rect, kind: AnnotationKind::Highlight{color}, author: String::new(), created: 0 }
    }
    pub fn note(page: usize, rect: [f32;4], text: &str) -> Self {
        Annotation { page, rect, kind: AnnotationKind::Note{text: text.to_string()}, author: String::new(), created: 0 }
    }
    pub fn ink(page: usize, rect: [f32;4], points: Vec<[f32;2]>, color: u32, width: f32) -> Self {
        Annotation { page, rect, kind: AnnotationKind::Ink{points, color, width}, author: String::new(), created: 0 }
    }
    pub fn hit_test(&self, x: f32, y: f32) -> bool {
        x >= self.rect[0] && x <= self.rect[2] && y >= self.rect[1] && y <= self.rect[3]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn highlight() {
        let a = Annotation::highlight(0, [0.1,0.1,0.5,0.2], 0xFFFF00);
        assert!(matches!(a.kind, AnnotationKind::Highlight{color:0xFFFF00}));
    }
    #[test] fn hit_test() {
        let a = Annotation::highlight(0, [0.2,0.2,0.8,0.8], 0);
        assert!(a.hit_test(0.5,0.5));
        assert!(!a.hit_test(0.1,0.1));
    }
}
