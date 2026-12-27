//! Plugbay v2 · 31:7226. Surface, Type, Brand and Status variables from Figma.
use iced::{Color, color};
pub const WIDTH: f32 = 1200.;
pub const HEIGHT: f32 = 780.;
pub const SIDEBAR: f32 = 232.;
pub const COLLAPSED: f32 = 68.;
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
    background:0x0d0e12,0xf4f5f8;
    sidebar:0x181a1f,0xf6f7fa;
    surface:0x15171c,0xffffff;
    hover:0x1a1d24,0xf0f3f8;
    well:0x0f1116,0xeff1f5;
    action:0x262a31,0xe7ebf0;
    selection:0x383d46,0xffffff;
    border:0x303237,0xe1e4e9;
    track:0x3d4146,0xd5d9da;
    text:0xf6f7fa,0x10131a;
    secondary:0xc2c6d1,0x424b5a;
    muted:0x9ea5b3,0x596374;
    primary:0xb4f030,0xb4f030;
    on_primary:0x0d0e12,0x0d0e12;
    accent:0xb4f030,0x476e09;
    highlight:0xb4f030,0x618d13;
    online:0x5be39e,0x087448;
    nearby:0xffc36d,0x904f00;
    low:0xff827d,0xbe3038;
    blue:0x78c5ff,0x0965aa;
    mint:0x58d8cc,0x04726d;
    iris:0xb8a3ff,0x6840bd;
    hero:0x1b2423,0xeef6e9;
}
