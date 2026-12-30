//! Shared desktop surfaces and semantic colors. Keep theme.toml aliases compatible.
use iced::{Color, color};
pub const WIDTH: f32 = 1120.;
pub const HEIGHT: f32 = 740.;
pub const SIDEBAR: f32 = 224.;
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
    background:0x101318,0xf6f8fc;
    sidebar:0x161a21,0xeef1f6;
    surface:0x1b2029,0xffffff;
    hover:0x303948,0xe9eff9;
    well:0x232a34,0xe7ecf4;
    action:0x303947,0xeff3fa;
    selection:0x233c5d,0xd6e6ff;
    border:0x2c343f,0xdce2eb;
    track:0x394351,0xd7dfeb;
    text:0xf3f6fc,0x151e2c;
    secondary:0xc2ccdb,0x425068;
    muted:0x99a6ba,0x55657b;
    primary:0x2766ce,0x1c5fc8;
    on_primary:0xffffff,0xffffff;
    accent:0x88bcff,0x145ab8;
    highlight:0x50dca2,0x16845d;
    online:0x6bdd94,0x137437;
    nearby:0xffbd59,0x925000;
    low:0xff827d,0xbe3038;
    blue:0x6bb5ff,0x0065d1;
    mint:0x58d8cc,0x04726d;
    iris:0xb8a3ff,0x6840bd;
    hero:0x283749,0xdce8f6;
}
