//! Shared desktop surfaces and semantic colors. Keep theme.toml aliases compatible.
use iced::{Color, color};
pub const WIDTH: f32 = 1120.;
pub const HEIGHT: f32 = 740.;
pub const SIDEBAR: f32 = 218.;
// Keep the macOS traffic lights entirely on the sidebar side of the divider.
pub const COLLAPSED: f32 = if cfg!(target_os = "macos") { 84. } else { 72. };
pub const INTER: &str = "Inter";
pub const MONO: &str = "IBM Plex Mono";
macro_rules! palettes {
    ($($role:ident:$dark:literal,$light:literal;)*)=>{
        #[derive(Clone,Copy,Debug,PartialEq)]
        pub struct Palette {$(pub $role:Color,)*}
        pub const DARK:Palette=Palette{$($role:color!($dark),)*};
        pub const LIGHT:Palette=Palette{$($role:color!($light),)*};
        impl Palette {
            pub fn set(&mut self,name:&str,color:Color)->Result<(),String>{
                let role=match name {
                "banner"=>"hero", "banner_border"|"badge_border"=>"border", "online_icon"|"switch_thumb"=>"highlight", "icon_background"|"switch_on"|"connected_badge"=>"action", "nav_background"=>"sidebar", "nav_active"=>"selection", "nav_label"=>"accent", _=>name};
                match role {$(stringify!($role)=>self.$role=color,)* _=>return Err(format!("Неизвестный цвет: {name}"))}
                Ok(())
            }
        }
    };
}
palettes! {
    background:0x1e1e20,0xf6f6f8;
    sidebar:0x29292c,0xe9e9ed;
    surface:0x2a2a2d,0xffffff;
    hover:0x323236,0xf1f1f5;
    well:0x38383c,0xe4e4e9;
    action:0x414145,0xffffff;
    selection:0x606065,0xffffff;
    border:0x414145,0xdedee3;
    track:0x515156,0xdadade;
    text:0xf6f6f7,0x1d1d1f;
    secondary:0xc5c5cb,0x49494f;
    muted:0xadadb5,0x62626b;
    primary:0x0766d7,0x0065d1;
    on_primary:0xffffff,0xffffff;
    accent:0x6bb5ff,0x005fca;
    highlight:0x40cf75,0x24994b;
    online:0x6bdd94,0x137437;
    nearby:0xffbd59,0x925000;
    low:0xff827d,0xbe3038;
    blue:0x6bb5ff,0x0065d1;
    mint:0x58d8cc,0x04726d;
    iris:0xb8a3ff,0x6840bd;
    hero:0x38383c,0xffffff;
}
