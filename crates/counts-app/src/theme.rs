use counts_db::config::ThemeMode;
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, RichText, Stroke,
    TextStyle, Theme, ThemePreference, Visuals,
};
use std::sync::Arc;

const INTER_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const INTER_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");
const INTER_BOLD: &[u8] = include_bytes!("../assets/fonts/Inter-Bold.ttf");

pub const FONT_MEDIUM: &str = "inter_medium";
pub const FONT_SEMIBOLD: &str = "inter_semibold";
pub const FONT_BOLD: &str = "inter_bold";

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg_canvas: Color32,
    pub bg_panel: Color32,
    pub bg_card: Color32,
    pub bg_subtle: Color32,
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
            bg_canvas: Color32::from_rgb(246, 248, 251),
            bg_panel: Color32::from_rgb(255, 255, 255),
            bg_card: Color32::from_rgb(255, 255, 255),
            bg_subtle: Color32::from_rgb(239, 243, 248),
            border: Color32::from_rgb(220, 226, 235),
            text_primary: Color32::from_rgb(17, 24, 39),
            text_muted: Color32::from_rgb(91, 103, 122),
            accent: Color32::from_rgb(37, 99, 235),
            inflow: Color32::from_rgb(13, 122, 95),
            outflow: Color32::from_rgb(190, 24, 45),
            udhaar: Color32::from_rgb(180, 83, 9),
            warning_bg: Color32::from_rgb(254, 243, 199),
            warning_fg: Color32::from_rgb(146, 64, 14),
        }
    }

    pub fn dark() -> Self {
        Self {
            bg_canvas: Color32::from_rgb(15, 19, 26),
            bg_panel: Color32::from_rgb(22, 27, 36),
            bg_card: Color32::from_rgb(27, 33, 44),
            bg_subtle: Color32::from_rgb(35, 43, 56),
            border: Color32::from_rgb(48, 58, 74),
            text_primary: Color32::from_rgb(236, 240, 246),
            text_muted: Color32::from_rgb(150, 163, 182),
            accent: Color32::from_rgb(96, 165, 250),
            inflow: Color32::from_rgb(52, 211, 153),
            outflow: Color32::from_rgb(248, 113, 113),
            udhaar: Color32::from_rgb(251, 191, 36),
            warning_bg: Color32::from_rgb(66, 41, 14),
            warning_fg: Color32::from_rgb(252, 211, 77),
        }
    }

    pub fn for_context(ctx: &egui::Context, mode: ThemeMode) -> Self {
        if is_dark_active(ctx, mode) {
            Self::dark()
        } else {
            Self::light()
        }
    }
}

/// Returns whether the dark palette is currently active for the given preference & OS theme.
pub fn is_dark_active(ctx: &egui::Context, mode: ThemeMode) -> bool {
    match mode {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::Auto => ctx.system_theme().unwrap_or(Theme::Light) == Theme::Dark,
    }
}

pub fn os_theme_label(ctx: &egui::Context) -> &'static str {
    match ctx.system_theme() {
        Some(Theme::Dark) => "Dark",
        Some(Theme::Light) => "Light",
        None => "Unknown (defaults to Light)",
    }
}

/// Installs the bundled Inter font family (Regular, Medium, SemiBold, Bold) with default fallbacks.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let existing_prop_fallbacks = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    fonts.font_data.insert(
        "inter_regular".to_owned(),
        Arc::new(FontData::from_static(INTER_REGULAR)),
    );
    fonts.font_data.insert(
        FONT_MEDIUM.to_owned(),
        Arc::new(FontData::from_static(INTER_MEDIUM)),
    );
    fonts.font_data.insert(
        FONT_SEMIBOLD.to_owned(),
        Arc::new(FontData::from_static(INTER_SEMIBOLD)),
    );
    fonts.font_data.insert(
        FONT_BOLD.to_owned(),
        Arc::new(FontData::from_static(INTER_BOLD)),
    );

    let with_fallbacks = |primary: &str| {
        let mut chain = vec![primary.to_owned()];
        for f in &existing_prop_fallbacks {
            if f != "Ubuntu-Light" && !chain.contains(f) {
                chain.push(f.clone());
            }
        }
        chain
    };

    fonts
        .families
        .insert(FontFamily::Proportional, with_fallbacks("inter_regular"));
    fonts.families.insert(
        FontFamily::Name(FONT_MEDIUM.into()),
        with_fallbacks(FONT_MEDIUM),
    );
    fonts.families.insert(
        FontFamily::Name(FONT_SEMIBOLD.into()),
        with_fallbacks(FONT_SEMIBOLD),
    );
    fonts.families.insert(
        FontFamily::Name(FONT_BOLD.into()),
        with_fallbacks(FONT_BOLD),
    );

    ctx.set_fonts(fonts);
}

/// Configures both Light and Dark egui styles and syncs theme preference with the OS when `Auto`.
pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    ctx.set_style_of(Theme::Light, build_style(false));
    ctx.set_style_of(Theme::Dark, build_style(true));
    ctx.options_mut(|o| {
        o.fallback_theme = Theme::Light;
    });

    let pref = match mode {
        ThemeMode::Auto => ThemePreference::System,
        ThemeMode::Light => ThemePreference::Light,
        ThemeMode::Dark => ThemePreference::Dark,
    };
    ctx.set_theme(pref);
}

fn build_style(dark: bool) -> egui::Style {
    let p = if dark { Palette::dark() } else { Palette::light() };
    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.panel_fill = p.bg_canvas;
    visuals.window_fill = p.bg_panel;
    visuals.faint_bg_color = p.bg_subtle;
    visuals.extreme_bg_color = p.bg_card;
    visuals.override_text_color = Some(p.text_primary);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.window_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.noninteractive.bg_fill = p.bg_panel;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);
    visuals.widgets.inactive.bg_fill = if dark {
        Color32::from_rgb(36, 44, 58)
    } else {
        Color32::from_rgb(241, 245, 249)
    };
    visuals.widgets.inactive.weak_bg_fill = visuals.widgets.inactive.bg_fill;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.bg_fill = p.bg_subtle;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    visuals.selection.bg_fill = p.accent;
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);

    let mut style = egui::Style {
        visuals,
        ..Default::default()
    };
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.window_margin = egui::Margin::same(16);
    style.spacing.interact_size.y = 28.0;

    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(22.0, FontFamily::Name(FONT_BOLD.into())),
    );
    style.text_styles.insert(
        TextStyle::Body,
        FontId::new(13.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(12.5, FontFamily::Name(FONT_MEDIUM.into())),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(11.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(12.0, FontFamily::Monospace),
    );

    style
}

/// Crisp Inter Bold text helper (used for page titles and brand wordmark).
pub fn bold_text(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .font(FontId::new(size, FontFamily::Name(FONT_BOLD.into())))
        .color(color)
}

/// Crisp Inter SemiBold text helper (used for section headings and KPI values).
pub fn semibold_text(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .font(FontId::new(size, FontFamily::Name(FONT_SEMIBOLD.into())))
        .color(color)
}

/// High-contrast foreground color on top of `bg` (dark ink on bright dark-mode accent, white on light-mode accent).
pub fn contrast_fg(bg: Color32) -> Color32 {
    let lum = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
    if lum > 150.0 {
        Color32::from_rgb(15, 23, 42)
    } else {
        Color32::WHITE
    }
}

/// Filled action button with high-contrast text in both Light and Dark themes.
pub fn filled_button(label: impl Into<String>, bg: Color32) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(label)
            .font(FontId::new(12.5, FontFamily::Name(FONT_SEMIBOLD.into())))
            .color(contrast_fg(bg)),
    )
    .fill(bg)
}

/// Primary filled action button with readable contrast in both Light and Dark modes.
pub fn primary_button(label: impl Into<String>, p: Palette) -> egui::Button<'static> {
    filled_button(label, p.accent)
}
