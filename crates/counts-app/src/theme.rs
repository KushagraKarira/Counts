use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg_canvas: Color32,
    pub bg_panel: Color32,
    pub bg_card: Color32,
    pub border: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub inflow: Color32,
    pub outflow: Color32,
    pub udhaar: Color32,
    pub warning_bg: Color32,
    pub warning_fg: Color32,
}

impl Palette {
    pub fn light() -> Self {
        Self {
            bg_canvas: Color32::from_rgb(245, 247, 250),
            bg_panel: Color32::from_rgb(255, 255, 255),
            bg_card: Color32::from_rgb(255, 255, 255),
            border: Color32::from_rgb(218, 224, 232),
            text_primary: Color32::from_rgb(24, 32, 44),
            text_muted: Color32::from_rgb(94, 108, 128),
            accent: Color32::from_rgb(29, 78, 216),
            inflow: Color32::from_rgb(15, 118, 110),
            outflow: Color32::from_rgb(185, 28, 28),
            udhaar: Color32::from_rgb(180, 83, 9),
            warning_bg: Color32::from_rgb(254, 243, 199),
            warning_fg: Color32::from_rgb(146, 64, 14),
        }
    }

    pub fn dark() -> Self {
        Self {
            bg_canvas: Color32::from_rgb(19, 23, 31),
            bg_panel: Color32::from_rgb(26, 31, 41),
            bg_card: Color32::from_rgb(31, 38, 50),
            border: Color32::from_rgb(52, 62, 79),
            text_primary: Color32::from_rgb(232, 237, 244),
            text_muted: Color32::from_rgb(148, 162, 182),
            accent: Color32::from_rgb(96, 165, 250),
            inflow: Color32::from_rgb(52, 211, 153),
            outflow: Color32::from_rgb(248, 113, 113),
            udhaar: Color32::from_rgb(251, 191, 36),
            warning_bg: Color32::from_rgb(69, 43, 15),
            warning_fg: Color32::from_rgb(252, 211, 77),
        }
    }

    pub fn for_mode(dark: bool) -> Self {
        if dark { Self::dark() } else { Self::light() }
    }
}

pub fn apply_theme(ctx: &egui::Context, dark: bool) {
    let p = Palette::for_mode(dark);
    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.panel_fill = p.bg_canvas;
    visuals.window_fill = p.bg_panel;
    visuals.extreme_bg_color = p.bg_card;
    visuals.override_text_color = Some(p.text_primary);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    visuals.selection.bg_fill = p.accent;
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);

    let theme = if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };

    let mut style = (*ctx.style_of(theme)).clone();
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size.y = 28.0;

    ctx.set_style_of(theme, style);
    ctx.set_theme(theme);
}
