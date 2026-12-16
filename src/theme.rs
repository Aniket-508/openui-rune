//! The renderer's default look: shadcn/ui's neutral zinc system. Black and white with
//! zinc greys, one hairline border colour, quiet shadows, and red only for errors.

use rune::{Color, Shadow};
use rune_kit_core::{
    ButtonMetrics, BySize, CheckboxColors, FieldMetrics, Kit, RadioLook, SegmentedMetrics,
    StateColors, SwitchLook, glyphs,
};

/// The zinc scale from Tailwind CSS, which shadcn/ui's neutral themes use.
pub mod zinc {
    pub const Z50: u32 = 0xfafafa;
    pub const Z100: u32 = 0xf4f4f5;
    pub const Z200: u32 = 0xe4e4e7;
    pub const Z300: u32 = 0xd4d4d8;
    pub const Z400: u32 = 0xa1a1aa;
    pub const Z500: u32 = 0x71717a;
    pub const Z600: u32 = 0x52525b;
    pub const Z700: u32 = 0x3f3f46;
    pub const Z800: u32 = 0x27272a;
    pub const Z900: u32 = 0x18181b;
    pub const Z950: u32 = 0x09090b;
}

const RED_600: u32 = 0xdc2626;
const RED_400: u32 = 0xf87171;

fn c(rgb: u32) -> Color {
    Color::srgb(rgb)
}

/// The Kit theme [`crate::Renderer`] draws with. Pass it to [`crate::render`] to match
/// the renderer's look in your own views, or start from it and change what you need.
pub fn theme(dark: bool) -> Kit {
    use zinc::*;
    let mut k = Kit::neutral(dark);
    let (bg, fg, card, muted, muted_fg, border, input, primary, primary_fg, ring, danger) = if dark
    {
        (
            Z950, Z50, Z950, Z800, Z400, Z800, Z800, Z50, Z900, Z500, RED_400,
        )
    } else {
        (
            0xffffff, Z950, 0xffffff, Z100, Z500, Z200, Z200, Z900, Z50, Z400, RED_600,
        )
    };
    // Status colours stay greyscale; only errors are red.
    let neutral = StateColors {
        bg: c(muted).alpha(0.5),
        fg: c(fg),
        border: c(border),
        icon: c(fg),
    };
    let p = &mut k.c;
    p.page = c(bg);
    p.bg_base = c(card);
    p.bg_deep = c(bg);
    p.layer_01 = c(muted).alpha(0.5);
    p.layer_02 = c(muted);
    p.layer_03 = c(if dark { Z700 } else { Z300 });
    p.layer_04 = c(primary);
    p.bg_inverse = c(primary);
    p.bg_contrast = c(primary);
    p.bg_button_neutral = c(card);
    p.bg_icon_button_contrast = c(primary);
    p.bg_accent = c(primary);
    p.submit_fg = c(primary_fg);
    p.submit_icon = c(primary_fg);
    p.text_base = c(fg);
    p.text_strong = c(fg);
    p.text_muted = c(muted_fg);
    p.text_weak = c(muted_fg);
    p.text_faint = c(muted_fg).alpha(0.8);
    p.text_inverse = c(primary_fg);
    p.text_contrast = c(primary_fg);
    p.text_invert_strong = c(primary_fg);
    p.text_accent = c(fg);
    p.icon_base = c(fg);
    p.icon_muted = c(muted_fg);
    p.icon_weaker = c(muted_fg);
    p.icon_faint = c(muted_fg).alpha(0.7);
    p.icon_inverse = c(primary_fg);
    p.icon_contrast = c(primary_fg);
    p.icon_accent = c(fg);
    p.border_muted = c(border);
    p.border_base = c(border);
    p.border_weak = c(border);
    p.border_strong = c(input);
    p.border_hover = c(ring);
    p.border_focus = c(ring);
    p.border_active = c(ring);
    p.border_disabled = c(border);
    p.std_border = c(border);
    p.std_icon = c(muted_fg);
    p.std_icon_invert = c(primary_fg);
    p.std_icon_strong = c(fg);
    p.std_text = c(fg);
    p.hover = c(muted).alpha(if dark { 0.8 } else { 1.0 });
    p.pressed = c(if dark { Z700 } else { Z200 });
    p.surface_base = c(muted);
    p.surface_weak = c(muted).alpha(0.5);
    p.surface_hover = c(muted);
    p.surface_raised = c(card);
    p.surface_raised_base = c(card);
    p.surface_raised_hover = c(muted);
    p.surface_float = c(primary);
    p.surface_disabled = c(muted);
    p.knob = c(if dark { Z950 } else { 0xffffff });
    p.knob_on = c(primary_fg);
    p.success = neutral;
    p.warning = neutral;
    p.info = neutral;
    p.danger = StateColors {
        bg: c(danger).alpha(0.06),
        fg: c(danger),
        border: c(danger).alpha(0.5),
        icon: c(danger),
    };
    let shadow = Color::BLACK.alpha(if dark { 0.3 } else { 0.05 });
    let ring_line = |col: u32| Shadow {
        spread: 1.0,
        color: c(col),
        ..Shadow::default()
    };
    let drop = |y: f32, blur: f32, a: f32| Shadow {
        y,
        blur,
        color: Color::BLACK.alpha(if dark { a * 4.0 } else { a }),
        ..Shadow::default()
    };
    // shadow-xs on controls, shadow-sm on cards, shadow-md on floating layers.
    k.elevation.raised = vec![
        Shadow {
            y: 1.0,
            blur: 2.0,
            color: shadow,
            ..Shadow::default()
        },
        ring_line(border),
    ];
    k.elevation.floating = vec![
        drop(4.0, 6.0, 0.07),
        drop(2.0, 4.0, 0.05),
        ring_line(border),
    ];
    k.elevation.overlay = vec![
        drop(10.0, 15.0, 0.08),
        drop(4.0, 6.0, 0.05),
        ring_line(border),
    ];
    k.elevation.md = vec![drop(4.0, 6.0, 0.07), drop(2.0, 4.0, 0.05)];
    k.elevation.button_neutral = vec![
        Shadow {
            y: 1.0,
            blur: 2.0,
            color: shadow,
            ..Shadow::default()
        },
        ring_line(input),
    ];
    k.elevation.button_contrast = vec![Shadow {
        y: 1.0,
        blur: 2.0,
        color: shadow,
        ..Shadow::default()
    }];
    // shadcn's --radius is 0.625rem (10 px); sm, md, lg and xl follow its scale.
    k.radius.xs = 4.0;
    k.radius.sm = 6.0;
    k.radius.md = 8.0;
    k.radius.lg = 10.0;
    k.radius.xl = 14.0;
    k.segments_fit_labels = true;
    // shadcn's control sizes: buttons and fields h-9 (36), sm h-8, lg h-10, rounded-md.
    let b = |height, padding_x| ButtonMetrics {
        height,
        padding_x,
        radius: 8.0,
        icon: 16.0,
    };
    k.metrics.button = Some(BySize {
        mini: b(24.0, 8.0),
        small: b(28.0, 10.0),
        regular: b(36.0, 16.0),
        large: b(40.0, 24.0),
        extra_large: b(44.0, 28.0),
    });
    k.metrics.field = Some(FieldMetrics {
        height: 36.0,
        large_height: 40.0,
        padding_x: 12.0,
        radius: 8.0,
        ..FieldMetrics::kit(&k)
    });
    // TabsList: a muted h-9 track with 3 points of groove round the raised trigger.
    k.metrics.segmented = Some(SegmentedMetrics {
        height: 36.0,
        padding_x: 12.0,
        radius: 10.0,
        inset: 3.0,
        gap: 0.0,
    });
    k.metrics.checkbox = Some(CheckboxColors {
        fill: c(primary),
        border: c(primary),
        mark: c(primary_fg),
        unchecked_fill: Some(Color::TRANSPARENT),
        unchecked_border: Some(c(input)),
        size: 16.0,
        radius: 4.0,
        border_width: 1.0,
    });
    k.metrics.radio_look = Some(RadioLook {
        dot_size: 8.0,
        border_width: 1.0,
        unchecked_fill: Some(Color::TRANSPARENT),
        unchecked_border: Some(c(input)),
        checked_fill: Some(Color::TRANSPARENT),
        checked_border: Some(c(input)),
        dot_fill: Some(c(primary)),
        ..RadioLook::flat(&k)
    });
    k.metrics.switch_look = Some(SwitchLook::flat(&k));
    // Lucide chevrons in place of solid disclosure triangles.
    k.glyph.caret_right = &glyphs::CHEVRON_RIGHT;
    k.glyph.triangle_right = &glyphs::CHEVRON_RIGHT;
    k.glyph.triangle_down = &glyphs::CHEVRON_DOWN;
    k
}
