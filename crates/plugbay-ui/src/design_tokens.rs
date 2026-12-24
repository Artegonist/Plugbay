//! Plugbay — macOS, Page 1, секция 3:2. Измерено через Figma MCP 2026-12-24.
//! Тёмные кадры 3:3, 6:2, 6:62, 6:114, 6:172; светлые 8:883, 8:957,
//! 8:1017, 8:1069, 8:1121. Образцы навигации 11:1174 и 11:1219.
//! Размеры указаны в логических пикселях; цвета — sRGB.
use iced::{Color, Font, font::Weight};

pub mod layout {
    pub const WINDOW_WIDTH: f32 = 1280.0;
    pub const WINDOW_HEIGHT: f32 = 820.0;
    pub const SIDEBAR: f32 = 238.0;
    pub const NAV_COLLAPSED: f32 = 72.0;
    pub const NAV_EXPANDED: f32 = 250.0;
    pub const NAV_INSET: f32 = 16.0;
    pub const NAV_ITEM_HEIGHT: f32 = 40.0;
    pub const NAV_ITEM_STEP: f32 = 46.0;
    pub const NAV_ICON: f32 = 20.0;
    pub const BRAND_INSET: f32 = 28.0;
    pub const CONTENT_LEFT: f32 = 36.0;
    pub const CONTENT_RIGHT: f32 = 32.0;
    pub const CONTENT_TOP: f32 = 32.0;
    pub const CONTENT_WIDTH: f32 = 974.0;
    pub const BODY_TOP: f32 = 132.0;
    pub const BANNER_HEIGHT: f32 = 48.0;
    pub const STATUS_DOT: f32 = 9.0;
    pub const ADD_WIDTH: f32 = 164.0;
    pub const ADD_HEIGHT: f32 = 40.0;
    pub const CARD_WIDTH: f32 = 306.0;
    pub const CARD_HEIGHT: f32 = 224.0;
    pub const CARD_GAP: f32 = 28.0;
    pub const CARD_INSET: f32 = 18.0;
    pub const DEVICE_ICON: f32 = 48.0;
    pub const DEVICE_GLYPH: f32 = 24.0;
    pub const CONNECTION_DOT: f32 = 6.0;
    pub const BATTERY_HEIGHT: f32 = 5.0;
    pub const BATTERY_WIDTH: f32 = 270.0;
    pub const PANEL_GAP: f32 = 20.0;
    pub const PANEL_INSET: f32 = 22.0;
    pub const PANEL_LEFT: f32 = 640.0;
    pub const PANEL_RIGHT: f32 = 314.0;
    pub const PANEL_HEIGHT: f32 = 274.0;
    pub const QUICK_HEIGHT: f32 = 54.0;
    pub const DETAIL_INSET: f32 = 24.0;
    pub const DETAIL_WIDTH: f32 = 620.0;
    pub const DETAIL_HEIGHT: f32 = 312.0;
    pub const DETAIL_ACTIONS: f32 = 334.0;
    pub const DETAIL_BATTERY_HEIGHT: f32 = 6.0;
    pub const DETAIL_BATTERY_WIDTH: f32 = 526.0;
    pub const DETAIL_ICON: f32 = 72.0;
    pub const DETAIL_SWITCH_W: f32 = 38.0;
    pub const DETAIL_SWITCH_H: f32 = 22.0;
    pub const INFO_STEP: f32 = 44.0;
    pub const SCAN_HEIGHT: f32 = 86.0;
    pub const FOUND_HEIGHT: f32 = 78.0;
    pub const FOUND_GAP: f32 = 18.0;
    pub const CONNECT_WIDTH: f32 = 144.0;
    pub const CONNECT_HEIGHT: f32 = 36.0;
    pub const SETTINGS_HEIGHT: f32 = 500.0;
    pub const SETTINGS_STEP: f32 = 96.0;
    pub const SWITCH_WIDTH: f32 = 42.0;
    pub const SWITCH_HEIGHT: f32 = 24.0;
    pub const FILTER_WIDTH: f32 = 86.0;
    pub const FILTER_HEIGHT: f32 = 34.0;
    pub const FEED_HEIGHT: f32 = 474.0;
    pub const EVENT_STEP: f32 = 82.0;
    pub const EVENT_ICON: f32 = 38.0;
    pub const STROKE: f32 = 1.0;
}

pub mod radius {
    pub const WINDOW: f32 = 18.0;
    pub const CARD: f32 = 14.0;
    pub const ICON: f32 = 13.0;
    pub const BUTTON: f32 = 10.0;
    pub const NAV_ITEM: f32 = 9.0;
    pub const BATTERY: f32 = 4.0;
    pub const ROW: f32 = 12.0;
    pub const EVENT: f32 = 11.0;
    pub const BADGE: f32 = 17.0;
    pub const DOT: f32 = 8.0;
    pub const SWITCH: f32 = 12.0;
}

pub const STROKE_WIDTHS: &[f32] = &[1.00, 1.35, 1.40, 1.45, 1.50, 1.60, 1.70, 1.80];

#[derive(Clone, Copy, Debug)]
pub struct TypeStyle {
    pub size: f32,
    pub weight: Weight,
}
impl TypeStyle {
    pub const fn font(self) -> Font {
        Font {
            weight: self.weight,
            ..Font::with_name(FONT_FAMILY)
        }
    }
}

pub const FONT_FAMILY: &str = "Inter";
// Во всех текстовых слоях: line height Auto, tracking 0%.
pub mod typography {
    use super::{TypeStyle, Weight};
    pub const MEDIUM_8: TypeStyle = TypeStyle {
        size: 8.0,
        weight: Weight::Medium,
    };
    pub const MEDIUM_9: TypeStyle = TypeStyle {
        size: 9.0,
        weight: Weight::Medium,
    };
    pub const REGULAR_9: TypeStyle = TypeStyle {
        size: 9.0,
        weight: Weight::Normal,
    };
    pub const SEMIBOLD_9: TypeStyle = TypeStyle {
        size: 9.0,
        weight: Weight::Semibold,
    };
    pub const MEDIUM_10: TypeStyle = TypeStyle {
        size: 10.0,
        weight: Weight::Medium,
    };
    pub const REGULAR_10: TypeStyle = TypeStyle {
        size: 10.0,
        weight: Weight::Normal,
    };
    pub const MEDIUM_11: TypeStyle = TypeStyle {
        size: 11.0,
        weight: Weight::Medium,
    };
    pub const REGULAR_11: TypeStyle = TypeStyle {
        size: 11.0,
        weight: Weight::Normal,
    };
    pub const SEMIBOLD_11: TypeStyle = TypeStyle {
        size: 11.0,
        weight: Weight::Semibold,
    };
    pub const MEDIUM_12: TypeStyle = TypeStyle {
        size: 12.0,
        weight: Weight::Medium,
    };
    pub const REGULAR_12: TypeStyle = TypeStyle {
        size: 12.0,
        weight: Weight::Normal,
    };
    pub const MEDIUM_13: TypeStyle = TypeStyle {
        size: 13.0,
        weight: Weight::Medium,
    };
    pub const REGULAR_13: TypeStyle = TypeStyle {
        size: 13.0,
        weight: Weight::Normal,
    };
    pub const SEMIBOLD_13: TypeStyle = TypeStyle {
        size: 13.0,
        weight: Weight::Semibold,
    };
    pub const MEDIUM_14: TypeStyle = TypeStyle {
        size: 14.0,
        weight: Weight::Medium,
    };
    pub const MEDIUM_15: TypeStyle = TypeStyle {
        size: 15.0,
        weight: Weight::Medium,
    };
    pub const MEDIUM_16: TypeStyle = TypeStyle {
        size: 16.0,
        weight: Weight::Medium,
    };
    pub const SEMIBOLD_16: TypeStyle = TypeStyle {
        size: 16.0,
        weight: Weight::Semibold,
    };
    pub const BOLD_18: TypeStyle = TypeStyle {
        size: 18.0,
        weight: Weight::Bold,
    };
    pub const MEDIUM_18: TypeStyle = TypeStyle {
        size: 18.0,
        weight: Weight::Medium,
    };
    pub const BOLD_19: TypeStyle = TypeStyle {
        size: 19.0,
        weight: Weight::Bold,
    };
    pub const BOLD_22: TypeStyle = TypeStyle {
        size: 22.0,
        weight: Weight::Bold,
    };
    pub const MEDIUM_24: TypeStyle = TypeStyle {
        size: 24.0,
        weight: Weight::Medium,
    };
    pub const BOLD_28: TypeStyle = TypeStyle {
        size: 28.0,
        weight: Weight::Bold,
    };
    pub const MEDIUM_28: TypeStyle = TypeStyle {
        size: 28.0,
        weight: Weight::Medium,
    };
}

pub const LIME: Color = iced::color!(0xB7F04C);

macro_rules! palettes {
    ($($role:ident: $dark:expr, $light:expr;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct Palette { $(pub $role: Color,)* }
        pub const DARK: Palette = Palette { $($role: $dark,)* };
        pub const LIGHT: Palette = Palette { $($role: $light,)* };
        impl Palette {
            pub fn set(&mut self, name: &str, color: Color) -> Result<(), String> {
                match name {
                    $(stringify!($role) => self.$role = color,)*
                    _ => return Err(format!("Неизвестный цвет: {name}")),
                }
                Ok(())
            }
        }
    };
}

// Роль: тёмная тема, светлая тема.
palettes! {
    background: iced::color!(0x0E1013), iced::color!(0xF2F5F7);
    sidebar: iced::color!(0x131518), iced::color!(0xE8EBF0);
    text: iced::color!(0xEDF0F2), iced::color!(0x1F242B);
    muted: iced::color!(0x858C96), iced::color!(0x636B78);
    selection: iced::color!(0x24292B), iced::color!(0xE5EBF0);
    system: iced::color!(0x1A1C21), iced::color!(0xF5F7FA);
    primary: iced::color!(0xC2F04F), iced::color!(0xC9EB8C);
    on_primary: iced::color!(0x121412), iced::color!(0x121412);
    banner: iced::color!(0x1A1F1F), iced::color!(0xE8F2D6);
    banner_border: iced::color!(0x29302B), iced::color!(0x29302B);
    highlight: iced::color!(0xC2F04F), iced::color!(0x578714);
    surface: iced::color!(0x171A1D), iced::color!(0xFFFFFF);
    border: iced::color!(0x292E33), iced::color!(0xD6DBE3);
    icon_background: iced::color!(0x242926), iced::color!(0xE5EBE3);
    track: iced::color!(0x2B3033), iced::color!(0xD6DBE3);
    online: iced::color!(0xB2EB40), iced::color!(0xB2EB40);
    online_icon: iced::color!(0xB8EE4F), iced::color!(0xB8EE4F);
    nearby: iced::color!(0xF5B242), iced::color!(0xF5B242);
    nearby_icon: iced::color!(0xEFB448), iced::color!(0xEFB448);
    offline: iced::color!(0x7A8594), iced::color!(0x7A8594);
    offline_icon: iced::color!(0x8993A1), iced::color!(0x8993A1);
    action: iced::color!(0x1F2126), iced::color!(0xF2F5F7);
    action_icon: iced::color!(0x929BA8), iced::color!(0x929BA8);
    connected_badge: iced::color!(0x1A241A), iced::color!(0xE8F2DB);
    badge_border: iced::color!(0x334729), iced::color!(0x578714);
    switch_on: iced::color!(0x384A26), iced::color!(0xE0EDCC);
    switch_thumb: iced::color!(0xC2F04F), iced::color!(0x6E9E2E);
    connect: iced::color!(0x1F241C), iced::color!(0xF0F5EB);
    hint: iced::color!(0x14171A), iced::color!(0xE8EBF0);
    scan_icon: iced::color!(0x202631), iced::color!(0x202631);
    accent: LIME, iced::color!(0x527A1D);
    filter: iced::color!(0x292E30), iced::color!(0xD6DBE3);
    nav_background: iced::color!(0x13171D), iced::color!(0xE5E9EF);
    nav_text: iced::color!(0xEDF0F3), iced::color!(0x202631);
    nav_muted: iced::color!(0x8993A1), iced::color!(0x636E7C);
    nav_active: iced::color!(0x242B1D), iced::color!(0xDDE8C9);
    nav_label: iced::color!(0xB8EE4F), iced::color!(0x405522);
    nav_separator: iced::color!(0x252B34), iced::color!(0xD7DDE5);
    nav_arrow: iced::color!(0x8B95A3), iced::color!(0x8B95A3);
}
