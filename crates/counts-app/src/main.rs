#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod backend;
mod theme;
mod updater;
mod views;

use app::CountsApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    updater::cleanup_old_binary();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Counts — JJ Fruits")
            .with_icon(build_rupee_note_icon())
            .with_inner_size(egui::vec2(1280.0, 800.0))
            .with_min_inner_size(egui::vec2(960.0, 620.0)),
        ..Default::default()
    };

    eframe::run_native(
        "Counts",
        options,
        Box::new(|cc| Ok(Box::new(CountsApp::new(cc)))),
    )
}

/// Generates a crisp 32x32 RGBA emerald Rupee note window icon with no external asset dependencies.
fn build_rupee_note_icon() -> egui::IconData {
    const W: usize = 32;
    const H: usize = 32;
    let mut rgba = vec![0u8; W * H * 4];

    let set_px = |buf: &mut [u8], x: usize, y: usize, col: [u8; 4]| {
        if x < W && y < H {
            let idx = (y * W + x) * 4;
            buf[idx..idx + 4].copy_from_slice(&col);
        }
    };

    let back = [9, 86, 59, 255];
    let front = [15, 128, 88, 255];
    let border = [214, 249, 234, 220];
    let med = [34, 152, 108, 255];
    let ink = [248, 253, 250, 255];

    // Stacked back note (shifted up-right)
    for y in 4..23 {
        for x in 4..30 {
            if (x == 4 || x == 29) && (y == 4 || y == 22) {
                continue;
            }
            set_px(&mut rgba, x, y, back);
        }
    }

    // Front banknote
    for y in 7..27 {
        for x in 2..28 {
            if (x == 2 || x == 27) && (y == 7 || y == 26) {
                continue;
            }
            set_px(&mut rgba, x, y, front);
        }
    }

    // Inner security border
    for x in 4..26 {
        set_px(&mut rgba, x, 9, border);
        set_px(&mut rgba, x, 24, border);
    }
    for y in 9..25 {
        set_px(&mut rgba, 4, y, border);
        set_px(&mut rgba, 25, y, border);
    }

    // Center medallion circle
    let cx = 14.5f32;
    let cy = 16.5f32;
    for y in 11..23 {
        for x in 9..21 {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            if dx * dx + dy * dy <= 25.0 {
                set_px(&mut rgba, x, y, med);
            }
        }
    }

    // Crisp side security dots
    for (dx, dy) in [(6, 16), (6, 17), (23, 16), (23, 17)] {
        set_px(&mut rgba, dx, dy, border);
    }

    // 7x9 pixel bitmap for ₹ centered inside medallion
    #[rustfmt::skip]
    const GLYPH: [&str; 9] = [
        "#######",
        "....##.",
        "#######",
        "....##.",
        ".####..",
        ".##....",
        "..##...",
        "...##..",
        "....##.",
    ];
    for (gy, row) in GLYPH.iter().enumerate() {
        for (gx, ch) in row.bytes().enumerate() {
            if ch == b'#' {
                set_px(&mut rgba, 11 + gx, 12 + gy, ink);
            }
        }
    }

    egui::IconData {
        rgba,
        width: W as u32,
        height: H as u32,
    }
}
