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
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.window_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.noninteractive.bg_fill = p.bg_panel;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);
    visuals.widgets.inactive.bg_fill = if dark {
        Color32::from_rgb(36, 44, 58)
    } else {
        Color32::from_rgb(241, 245, 249)
    };
    visuals.widgets.inactive.weak_bg_fill = visuals.widgets.inactive.bg_fill;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.bg_fill = p.bg_subtle;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    visuals.widgets.open.bg_fill = p.bg_subtle;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.open.corner_radius = CornerRadius::same(6);
    visuals.selection.bg_fill = p.accent;
    visuals.selection.stroke = Stroke::new(1.0, contrast_fg(p.accent));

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

/// Subtle translucent accent surface fill with guaranteed readable contrast against `p.accent` or `p.text_primary`.
fn accent_tint(bg_accent: Color32, dark: bool) -> Color32 {
    let alpha = if dark { 46 } else { 28 };
    Color32::from_rgba_unmultiplied(bg_accent.r(), bg_accent.g(), bg_accent.b(), alpha)
}

/// Renders a crisp vector Indian Rupee banknote logo (scalable at any DPI, no external image asset).
pub fn draw_rupee_note_logo(ui: &mut egui::Ui, width: f32, height: f32, p: Palette) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let painter = ui.painter_at(rect);

    let dark = p.bg_canvas.r() < 60;
    let note_bg = if dark {
        Color32::from_rgb(19, 148, 102)
    } else {
        Color32::from_rgb(15, 128, 88)
    };
    let note_back = if dark {
        Color32::from_rgb(11, 92, 63)
    } else {
        Color32::from_rgb(9, 86, 59)
    };
    let border_mint = Color32::from_rgba_unmultiplied(236, 253, 245, 200);
    let medallion_bg = Color32::from_rgba_unmultiplied(236, 253, 245, 42);
    let ink = Color32::from_rgb(248, 253, 250);

    // Subtle offset backing note to give a crisp stacked-banknote silhouette
    let offset = (height * 0.08).clamp(2.0, 3.5);
    let back_rect = egui::Rect::from_min_max(
        egui::pos2(rect.left() + offset, rect.top()),
        egui::pos2(rect.right(), rect.bottom() - offset),
    );
    let front_rect = egui::Rect::from_min_max(
        egui::pos2(rect.left(), rect.top() + offset),
        egui::pos2(rect.right() - offset, rect.bottom()),
    );
    let radius = CornerRadius::same((height * 0.14).round().clamp(3.0, 6.0) as u8);

    painter.rect_filled(back_rect, radius, note_back);
    painter.rect_filled(front_rect, radius, note_bg);

    // Inner security border frame
    let inset = (height * 0.11).clamp(2.5, 4.0);
    let inner = front_rect.shrink(inset);
    painter.rect_stroke(
        inner,
        CornerRadius::same(2),
        Stroke::new(1.0, border_mint),
        egui::StrokeKind::Inside,
    );

    // Side security dashes / dots (classic currency note detail)
    let dot_r = (height * 0.045).clamp(1.1, 2.0);
    painter.circle_filled(
        egui::pos2(inner.left() + dot_r * 2.2, inner.center().y),
        dot_r,
        border_mint,
    );
    painter.circle_filled(
        egui::pos2(inner.right() - dot_r * 2.2, inner.center().y),
        dot_r,
        border_mint,
    );

    // Center watermark medallion circle + crisp ₹ glyph
    let med_r = inner.height() * 0.42;
    painter.circle_filled(front_rect.center(), med_r, medallion_bg);
    painter.text(
        front_rect.center() + egui::vec2(0.0, 0.5),
        egui::Align2::CENTER_CENTER,
        "₹",
        FontId::new(front_rect.height() * 0.62, FontFamily::Name(FONT_BOLD.into())),
        ink,
    );

    response
}

/// Shared brand header showing the Rupee note logo, Counts wordmark, and subtitle.
pub fn brand_header(
    ui: &mut egui::Ui,
    logo_height: f32,
    title_size: f32,
    subtitle: &str,
    p: Palette,
) {
    let logo_width = (logo_height * 1.58).round();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        draw_rupee_note_logo(ui, logo_width, logo_height, p);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(bold_text("Counts", title_size, p.text_primary));
            ui.label(
                RichText::new(subtitle)
                    .size((title_size * 0.48).clamp(11.0, 13.0))
                    .color(p.text_muted),
            );
        });
    });
}

/// Left-aligned sidebar navigation item with high-contrast active state and right-aligned shortcut hint.
pub fn sidebar_nav_button(
    ui: &mut egui::Ui,
    width: f32,
    selected: bool,
    label: &str,
    shortcut: Option<&str>,
    p: Palette,
) -> egui::Response {
    let height = 32.0;
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    let painter = ui.painter_at(rect);
    let dark = p.bg_canvas.r() < 60;
    let radius = CornerRadius::same(7);

    if selected {
        let fill = accent_tint(p.accent, dark);
        painter.rect_filled(rect, radius, fill);
        // Crisp left accent indicator bar
        let bar = egui::Rect::from_min_max(
            egui::pos2(rect.left(), rect.top() + 5.0),
            egui::pos2(rect.left() + 3.0, rect.bottom() - 5.0),
        );
        painter.rect_filled(bar, CornerRadius::same(2), p.accent);
    } else if response.hovered() {
        painter.rect_filled(rect, radius, p.bg_subtle);
    }

    let text_color = if selected {
        if dark {
            Color32::from_rgb(147, 197, 253)
        } else {
            Color32::from_rgb(29, 78, 216)
        }
    } else {
        p.text_primary
    };
    let font_family = if selected {
        FontFamily::Name(FONT_SEMIBOLD.into())
    } else {
        FontFamily::Name(FONT_MEDIUM.into())
    };
    painter.text(
        egui::pos2(rect.left() + 12.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::new(13.0, font_family),
        text_color,
    );

    if let Some(key) = shortcut {
        let hint_color = if selected {
            text_color.gamma_multiply(0.8)
        } else {
            p.text_muted
        };
        painter.text(
            egui::pos2(rect.right() - 10.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            key,
            FontId::new(10.5, FontFamily::Proportional),
            hint_color,
        );
    }

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// High-contrast selectable sub-tab pill (avoids unreadable accent-on-accent `selectable_label`).
pub fn sub_tab_button(
    ui: &mut egui::Ui,
    selected: bool,
    label: &str,
    p: Palette,
) -> egui::Response {
    let bg = if selected {
        p.accent
    } else {
        Color32::TRANSPARENT
    };
    let fg = if selected {
        contrast_fg(p.accent)
    } else {
        p.text_primary
    };
    let font = if selected {
        FontFamily::Name(FONT_SEMIBOLD.into())
    } else {
        FontFamily::Name(FONT_MEDIUM.into())
    };
    let btn = egui::Button::new(RichText::new(label).font(FontId::new(12.5, font)).color(fg))
        .fill(bg)
        .stroke(if selected {
            Stroke::NONE
        } else {
            Stroke::new(1.0, Color32::TRANSPARENT)
        })
        .corner_radius(CornerRadius::same(6));
    ui.add(btn)
}

/// Renders a `YYYY-MM-DD` text input alongside a calendar popup selector.
pub fn date_input_with_picker(
    ui: &mut egui::Ui,
    id_salt: impl egui::AsIdSalt,
    date_text: &mut String,
    width: f32,
) -> bool {
    date_input_with_format(ui, id_salt, date_text, width, "%Y-%m-%d")
}

fn to_jiff_date(d: chrono::NaiveDate) -> jiff::civil::Date {
    use chrono::Datelike;
    jiff::civil::Date::new(d.year() as i16, d.month() as i8, d.day() as i8)
        .unwrap_or_else(|_| jiff::civil::date(2026, 1, 1))
}

fn to_naive_date(d: jiff::civil::Date) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::from_ymd_opt(d.year() as i32, d.month() as u32, d.day() as u32)
}

/// Renders a merged date button that opens a calendar selector popup and syncs back into `date_text`.
pub fn date_input_with_format(
    ui: &mut egui::Ui,
    id_salt: impl egui::AsIdSalt,
    date_text: &mut String,
    _width: f32,
    fmt: &str,
) -> bool {
    let naive = chrono::NaiveDate::parse_from_str(date_text.trim(), "%Y-%m-%d")
        .or_else(|_| chrono::NaiveDate::parse_from_str(date_text.trim(), "%d-%m-%Y"))
        .unwrap_or_else(|_| chrono::Local::now().date_naive());
    let mut jdate = to_jiff_date(naive);
    let picked = ui
        .push_id(id_salt, |ui| {
            ui.add(
                egui_extras::DatePickerButton::new(&mut jdate)
                    .format("%d %b %Y")
                    .show_icon(true),
            )
        })
        .inner;
    if picked.changed()
        && let Some(nd) = to_naive_date(jdate)
    {
        *date_text = nd.format(fmt).to_string();
        return true;
    }
    false
}

/// Renders a standalone calendar selector button for a `NaiveDate`.
pub fn date_selector(
    ui: &mut egui::Ui,
    id_salt: impl egui::AsIdSalt,
    date: &mut chrono::NaiveDate,
) -> bool {
    let mut jdate = to_jiff_date(*date);
    let picked = ui
        .push_id(id_salt, |ui| {
            ui.add(
                egui_extras::DatePickerButton::new(&mut jdate)
                    .format("%d %b %Y")
                    .show_icon(true),
            )
        })
        .inner;
    if picked.changed()
        && let Some(nd) = to_naive_date(jdate)
    {
        *date = nd;
        return true;
    }
    false
}

/// Renders merged From / To calendar selector buttons that auto-clamp `from <= to`.
pub fn date_range_selectors(
    ui: &mut egui::Ui,
    id_salt: impl egui::AsIdSalt + Copy,
    from: &mut chrono::NaiveDate,
    to: &mut chrono::NaiveDate,
) -> bool {
    let mut changed = false;
    if date_selector(ui, (id_salt, "from"), from) {
        if *from > *to {
            *to = *from;
        }
        changed = true;
    }
    ui.label("–");
    if date_selector(ui, (id_salt, "to"), to) {
        if *to < *from {
            *from = *to;
        }
        changed = true;
    }
    changed
}

/// Renders a single-line search bar that automatically gains focus when Ctrl+F (Cmd+F) is pressed.
pub fn search_input(
    ui: &mut egui::Ui,
    value: &mut String,
    width: f32,
    hint: &str,
) -> egui::Response {
    let resp = ui.add(
        egui::TextEdit::singleline(value)
            .desired_width(width)
            .hint_text(hint),
    );
    if ui
        .ctx()
        .input(|i| i.modifiers.command && i.key_pressed(egui::Key::F))
    {
        resp.request_focus();
    }
    resp
}

fn days_in_month(year: i32, month: u32) -> u32 {
    use chrono::Datelike;
    let (ny, nm) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    chrono::NaiveDate::from_ymd_opt(ny, nm, 1)
        .and_then(|d| d.pred_opt())
        .map(|d| d.day())
        .unwrap_or(30)
}

fn prev_year_month(year: i32, month: u32) -> (i32, u32) {
    if month <= 1 {
        (year - 1, 12)
    } else {
        (year, month - 1)
    }
}

fn next_year_month(year: i32, month: u32) -> (i32, u32) {
    if month >= 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    }
}

/// Returns the `(start, end)` dates for mandi settlement cycle `idx` (`0` = 1–10, `1` = 11–20, `2` = 21–30/31).
pub fn dekad_range_for_month(year: i32, month: u32, idx: u8) -> (chrono::NaiveDate, chrono::NaiveDate) {
    let last = days_in_month(year, month);
    let (sd, ed) = match idx {
        0 => (1, 10),
        1 => (11, 20),
        _ => (21, last),
    };
    let s = chrono::NaiveDate::from_ymd_opt(year, month, sd)
        .unwrap_or_else(|| chrono::Local::now().date_naive());
    let e = chrono::NaiveDate::from_ymd_opt(year, month, ed).unwrap_or(s);
    (s, e)
}

/// Returns the most recent started `(start, end)` for dekad `idx` relative to `today`.
pub fn recent_dekad_range(today: chrono::NaiveDate, idx: u8) -> (chrono::NaiveDate, chrono::NaiveDate) {
    use chrono::Datelike;
    let (s, e) = dekad_range_for_month(today.year(), today.month(), idx);
    if s > today {
        let (py, pm) = prev_year_month(today.year(), today.month());
        dekad_range_for_month(py, pm, idx)
    } else {
        (s, e)
    }
}

/// Steps backward (`delta = -1`) or forward (`delta = 1`) through 10/11-day mandi settlement cycles.
pub fn step_dekad_range(
    current_from: chrono::NaiveDate,
    current_to: chrono::NaiveDate,
    delta: i32,
    today: chrono::NaiveDate,
) -> (chrono::NaiveDate, chrono::NaiveDate) {
    use chrono::Datelike;
    let is_dekad = matches!(current_from.day(), 1 | 11 | 21)
        && current_from.year() == current_to.year()
        && current_from.month() == current_to.month();

    let (mut y, mut m, mut idx): (i32, u32, i32) = if is_dekad {
        let i = match current_from.day() {
            1 => 0,
            11 => 1,
            _ => 2,
        };
        (current_from.year(), current_from.month(), i)
    } else {
        let i = if today.day() <= 10 {
            0
        } else if today.day() <= 20 {
            1
        } else {
            2
        };
        (today.year(), today.month(), i)
    };

    idx += delta;
    while idx < 0 {
        let (py, pm) = prev_year_month(y, m);
        y = py;
        m = pm;
        idx += 3;
    }
    while idx > 2 {
        let (ny, nm) = next_year_month(y, m);
        y = ny;
        m = nm;
        idx -= 3;
    }

    dekad_range_for_month(y, m, idx as u8)
}

/// Renders compact mandi 10/11-day settlement cycle buttons (`<`, `1-10`, `11-20`, `21-30/31`, `>`).
/// Returns `true` and updates `from` / `to` when clicked.
pub fn mandi_cycle_buttons(
    ui: &mut egui::Ui,
    today: chrono::NaiveDate,
    from: &mut chrono::NaiveDate,
    to: &mut chrono::NaiveDate,
) -> bool {
    use chrono::Datelike;
    let mut changed = false;

    if ui
        .small_button("<")
        .on_hover_text("Previous 10/11-day mandi settlement cycle")
        .clicked()
    {
        let (nf, nt) = step_dekad_range(*from, *to, -1, today);
        *from = nf;
        *to = nt;
        changed = true;
    }

    for idx in 0u8..=2 {
        let (cf, ct) = recent_dekad_range(today, idx);
        let label = match idx {
            0 => "1–10".to_string(),
            1 => "11–20".to_string(),
            _ => format!("21–{}", ct.day()),
        };
        let active = *from == cf && *to == ct;
        if ui
            .selectable_label(active, &label)
            .on_hover_text(format!(
                "Mandi settlement cycle: {} to {}",
                cf.format("%d %b %Y"),
                ct.format("%d %b %Y")
            ))
            .clicked()
        {
            *from = cf;
            *to = ct;
            changed = true;
        }
    }

    if ui
        .small_button(">")
        .on_hover_text("Next 10/11-day mandi settlement cycle")
        .clicked()
    {
        let (nf, nt) = step_dekad_range(*from, *to, 1, today);
        *from = nf;
        *to = nt;
        changed = true;
    }

    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn mandi_dekad_ranges_handle_month_lengths_and_leap_year() {
        let d = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        assert_eq!(
            recent_dekad_range(d, 0),
            (
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                NaiveDate::from_ymd_opt(2027, 1, 10).unwrap()
            )
        );
        // 11-20 and 21-31 fall back to Dec 2026 when today is 2 Jan 2027
        assert_eq!(
            recent_dekad_range(d, 1),
            (
                NaiveDate::from_ymd_opt(2026, 12, 11).unwrap(),
                NaiveDate::from_ymd_opt(2026, 12, 20).unwrap()
            )
        );
        assert_eq!(
            recent_dekad_range(d, 2),
            (
                NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(),
                NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()
            )
        );

        // Leap Feb vs non-leap Feb 3rd dekad
        assert_eq!(
            dekad_range_for_month(2024, 2, 2),
            (
                NaiveDate::from_ymd_opt(2024, 2, 21).unwrap(),
                NaiveDate::from_ymd_opt(2024, 2, 29).unwrap()
            )
        );
        assert_eq!(
            dekad_range_for_month(2026, 2, 2),
            (
                NaiveDate::from_ymd_opt(2026, 2, 21).unwrap(),
                NaiveDate::from_ymd_opt(2026, 2, 28).unwrap()
            )
        );

        // Step backward across year boundary and forward again
        let (f0, t0) = recent_dekad_range(d, 0);
        let (f_prev, t_prev) = step_dekad_range(f0, t0, -1, d);
        assert_eq!(
            (f_prev, t_prev),
            (
                NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(),
                NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()
            )
        );
        assert_eq!(step_dekad_range(f_prev, t_prev, 1, d), (f0, t0));
    }
}

