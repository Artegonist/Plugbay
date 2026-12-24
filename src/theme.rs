use eframe::egui::{Color32, Context, CornerRadius, Stroke, Visuals};

const fn hex(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub name: &'static str,
    pub dark: bool,
    pub bg: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub accent: Color32,
}

macro_rules! theme {
    ($n:expr, $d:expr, $bg:expr, $p:expr, $c:expr, $t:expr, $dim:expr, $a:expr) => {
        Theme { name: $n, dark: $d, bg: hex($bg), panel: hex($p), card: hex($c),
                text: hex($t), dim: hex($dim), accent: hex($a) }
    };
}

// Forest and Frost colors come from Snowflake-dots.
pub const THEMES: [Theme; 4] = [
    theme!("macOS Dark", true, 0x1e1e1e, 0x2a2a2c, 0x38383a, 0xf5f5f7, 0x98989d, 0x0a84ff),
    theme!("macOS Light", false, 0xe8e8ed, 0xf6f6f8, 0xffffff, 0x1d1d1f, 0x6e6e73, 0x007aff),
    theme!("Snowflake Forest", true, 0x111712, 0x1b241c, 0x2a322d, 0xeef3ef, 0x8fa196, 0x5fa77c),
    theme!("Snowflake Frost", false, 0xd7e4ea, 0xeef4f7, 0xe3edf1, 0x1b2b33, 0x5c7480, 0x3a8fb7),
];

impl Theme {
    pub fn apply(&self, ctx: &Context) {
        let mut v = if self.dark { Visuals::dark() } else { Visuals::light() };
        v.override_text_color = Some(self.text);
        v.panel_fill = self.bg;
        v.window_fill = self.panel;
        v.extreme_bg_color = self.card;
        v.selection.bg_fill = self.accent.gamma_multiply(0.45);
        v.selection.stroke = Stroke::new(1.0, self.accent);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(8);
            w.weak_bg_fill = self.card;
            w.bg_fill = self.card;
        }
        v.widgets.hovered.weak_bg_fill = self.accent.gamma_multiply(0.25);
        ctx.set_visuals(v);
    }
}
