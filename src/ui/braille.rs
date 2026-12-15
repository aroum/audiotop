use ratatui::style::Color;

/// Braille Matrix with sub-character 2x4 resolution
/// Each character represents a 2 (width) x 4 (height) pixel block.
pub struct BrailleCanvas {
    pub char_width: usize,
    pub char_height: usize,
    pub pixel_width: usize,
    pub pixel_height: usize,
    pixels: Vec<bool>,
    colors: Vec<Color>,
}

const BRAILLE_DOTS: [[u32; 4]; 2] = [
    [0x01, 0x02, 0x04, 0x40], // Column 0 (x=0, y=0..3)
    [0x08, 0x10, 0x20, 0x80], // Column 1 (x=1, y=0..3)
];

impl BrailleCanvas {
    pub fn new(char_width: usize, char_height: usize) -> Self {
        let pixel_width = char_width * 2;
        let pixel_height = char_height * 4;
        let total_pixels = pixel_width * pixel_height;
        let total_chars = char_width * char_height;

        Self {
            char_width,
            char_height,
            pixel_width,
            pixel_height,
            pixels: vec![false; total_pixels],
            colors: vec![Color::White; total_chars],
        }
    }

    #[inline]
    pub fn set_pixel(&mut self, px: usize, py: usize, color: Color) {
        if px < self.pixel_width && py < self.pixel_height {
            self.pixels[py * self.pixel_width + px] = true;
            let cx = px / 2;
            let cy = py / 4;
            self.colors[cy * self.char_width + cx] = color;
        }
    }

    /// Draw a line between two pixel coordinates using Bresenham's algorithm
    pub fn draw_line(&mut self, x0: isize, y0: isize, x1: isize, y1: isize, color: Color) {
        let mut x = x0;
        let mut y = y0;
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;

        loop {
            if x >= 0
                && (x as usize) < self.pixel_width
                && y >= 0
                && (y as usize) < self.pixel_height
            {
                self.set_pixel(x as usize, y as usize, color);
            }

            if x == x1 && y == y1 {
                break;
            }

            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    /// Get the braille character and color for a specific character cell
    pub fn get_char(&self, cx: usize, cy: usize) -> (char, Color) {
        if cx >= self.char_width || cy >= self.char_height {
            return (' ', Color::Reset);
        }

        let px_base = cx * 2;
        let py_base = cy * 4;
        let mut byte: u32 = 0;

        for dx in 0..2 {
            for dy in 0..4 {
                let px = px_base + dx;
                let py = py_base + dy;
                if px < self.pixel_width
                    && py < self.pixel_height
                    && self.pixels[py * self.pixel_width + px]
                {
                    byte |= BRAILLE_DOTS[dx][dy];
                }
            }
        }

        let ch = if byte == 0 {
            ' '
        } else {
            char::from_u32(0x2800 + byte).unwrap_or(' ')
        };

        (ch, self.colors[cy * self.char_width + cx])
    }
}
