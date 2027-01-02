//! One explicit entry per supported model. A family name alone is never a match.
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    Huawei(u8),
    NtLink(&'static str),
    MdrV1,
    MdrV2,
    GalaxyStandard,
    GalaxyNew,
    Soundcore,
    HeyMelody,
    Realme,
    Rcsp,
    EarFun,
    Bose,
    Jbl,
    Tozo,
    Watch,
    UsbHid,
    Reserved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Buds,
    Headphones,
    Neckband,
    Watch,
}

macro_rules! devices {
    ($($model:ident, $slug:literal, $name:literal, $form:ident, $protocol:expr;)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
        pub enum DeviceModel {
            $($model,)+
            UsbHeadset, BatteryService, AppleContinuity,
        }
        impl DeviceModel {
            /// Stable IDs shared by captures, the emulator and headless clients.
            pub const CATALOG: &'static [(&'static str, Self)] = &[$(($slug, Self::$model),)+];
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$model => $name,)+
                    Self::UsbHeadset => "USB Headset",
                    Self::BatteryService => "BLE Battery Service",
                    Self::AppleContinuity => "AirPods / Beats",
                }
            }
            pub fn protocol(self) -> Protocol {
                use Protocol::*;
                match self {
                    $(Self::$model => $protocol,)+
                    Self::UsbHeadset => UsbHid,
                    Self::BatteryService | Self::AppleContinuity => Reserved,
                }
            }
            pub fn form(self) -> Form {
                match self {
                    $(Self::$model => Form::$form,)+
                    Self::UsbHeadset => Form::Headphones,
                    Self::BatteryService | Self::AppleContinuity => Form::Buds,
                }
            }
        }
    };
}

devices! {
    // ── Не переставлять: тесты ждут эти шесть первыми ──
    HuaweiFreeBuds5i, "freebuds", "HUAWEI FreeBuds 5i", Buds, Huawei(16);
    CmfWatch2Pro, "watch", "CMF Watch Pro 2", Watch, Watch;
    CmfBuds2Pro, "cmf", "CMF Buds Pro 2", Buds, NtLink("B172");
    SonyXm5, "xm5", "Sony WH-1000XM5", Headphones, MdrV2;
    NothingEar2, "ear2", "Nothing Ear (2)", Buds, NtLink("B155");
    NothingEarA, "ear-a", "Nothing Ear (a)", Buds, NtLink("B162");

    // ── Nothing ──
    NothingEar2024, "ear", "Nothing Ear (2024)", Buds, NtLink("B171");
    NothingEar1, "ear1", "Nothing Ear (1)", Buds, NtLink("B181");
    NothingEar3, "ear3", "Nothing Ear (3)", Buds, NtLink("B173");
    NothingEarStick, "ear-stick", "Nothing Ear (stick)", Buds, NtLink("B157");
    NothingEarOpen, "ear-open", "Nothing Ear (open)", Buds, NtLink("B174");
    NothingHeadphone1, "headphone-1", "Nothing Headphone (1)", Headphones, NtLink("B170");

    // ── CMF ──
    CmfBuds, "cmf-buds", "CMF Buds", Buds, NtLink("B168");
    CmfBudsPro, "cmf-pro", "CMF Buds Pro", Buds, NtLink("B163");
    CmfBuds2, "cmf-2", "CMF Buds 2", Buds, NtLink("B179");
    CmfHeadphonePro, "cmf-headphone", "CMF Headphone Pro", Headphones, NtLink("Headphone Pro");
    CmfNeckbandPro, "cmf-neckband", "CMF Neckband Pro", Neckband, NtLink("B164");

    // ── Huawei ──
    HuaweiFreeBuds3, "freebuds-3", "HUAWEI FreeBuds 3", Buds, Huawei(1);
    HuaweiFreeBuds4i, "freebuds-4i", "HUAWEI FreeBuds 4i", Buds, Huawei(16);
    HuaweiFreeBuds6i, "freebuds-6i", "HUAWEI FreeBuds 6i", Buds, Huawei(1);
    HuaweiFreeBuds7, "freebuds-7", "HUAWEI FreeBuds 7", Buds, Huawei(1);
    HuaweiFreeBuds7i, "freebuds-7i", "HUAWEI FreeBuds 7i", Buds, Huawei(1);
    HuaweiFreeBudsPro, "freebuds-pro", "HUAWEI FreeBuds Pro", Buds, Huawei(1);
    HuaweiFreeBudsPro2, "freebuds-pro-2", "HUAWEI FreeBuds Pro 2", Buds, Huawei(1);
    HuaweiFreeBudsPro3, "freebuds-pro-3", "HUAWEI FreeBuds Pro 3", Buds, Huawei(1);
    HuaweiFreeBudsPro4, "freebuds-pro-4", "HUAWEI FreeBuds Pro 4", Buds, Huawei(1);
    HuaweiFreeBudsPro5, "freebuds-pro-5", "HUAWEI FreeBuds Pro 5", Buds, Huawei(1);
    HuaweiFreeBudsSe, "freebuds-se", "HUAWEI FreeBuds SE", Buds, Huawei(16);
    HuaweiFreeBudsSe2, "freebuds-se-2", "HUAWEI FreeBuds SE 2", Buds, Huawei(1);
    HuaweiFreeBudsSe3, "freebuds-se-3", "HUAWEI FreeBuds SE 3", Buds, Huawei(1);
    HuaweiFreeBudsSe4, "freebuds-se-4", "HUAWEI FreeBuds SE 4 ANC", Buds, Huawei(1);
    HuaweiFreeBudsStudio, "freebuds-studio", "HUAWEI FreeBuds Studio", Headphones, Huawei(1);
    HuaweiFreeClip, "freeclip", "HUAWEI FreeClip", Buds, Huawei(1);
    HuaweiFreeClip2, "freeclip-2", "HUAWEI FreeClip 2", Buds, Huawei(1);
    HuaweiFreeLacePro, "freelace-pro", "HUAWEI FreeLace Pro", Neckband, Huawei(16);
    HuaweiFreeLacePro2, "freelace-pro-2", "HUAWEI FreeLace Pro 2", Neckband, Huawei(1);

    // ── Honor ──
    HonorEarbuds2, "honor-2", "HONOR Earbuds 2", Buds, Huawei(16);
    HonorEarbuds2Se, "honor-2-se", "HONOR Earbuds 2 SE", Buds, Huawei(16);
    HonorEarbuds2Lite, "honor-2-lite", "HONOR Earbuds 2 Lite", Buds, Huawei(16);
    HonorEarbuds3Pro, "honor-3-pro", "HONOR Earbuds 3 Pro", Buds, Huawei(16);
    HonorEarbudsS2, "honor-s2", "HONOR Earbuds S2", Buds, Huawei(1);
    HonorEarbudsX10Pro, "honor-x10-pro", "HONOR Earbuds X10 Pro", Buds, Huawei(1);

    // ── Samsung ──
    GalaxyBuds, "buds-plus", "Samsung Galaxy Buds+", Buds, GalaxyStandard;
    GalaxyOn, "buds-on", "Samsung Galaxy Buds On", Buds, GalaxyNew;
    GalaxyLive, "buds-live", "Samsung Galaxy Buds Live", Buds, GalaxyStandard;
    GalaxyPro, "buds-pro", "Samsung Galaxy Buds Pro", Buds, GalaxyStandard;
    Galaxy2, "buds2", "Samsung Galaxy Buds2", Buds, GalaxyNew;
    Galaxy2Pro, "buds2-pro", "Samsung Galaxy Buds2 Pro", Buds, GalaxyNew;
    GalaxyFe, "buds-fe", "Samsung Galaxy Buds FE", Buds, GalaxyNew;
    GalaxyCore, "buds-core", "Samsung Galaxy Buds Core", Buds, GalaxyNew;
    Galaxy3, "buds3", "Samsung Galaxy Buds3", Buds, GalaxyNew;
    Galaxy3Pro, "buds3-pro", "Samsung Galaxy Buds3 Pro", Buds, GalaxyNew;
    Galaxy3Fe, "buds3-fe", "Samsung Galaxy Buds3 FE", Buds, GalaxyNew;
    Galaxy4, "buds4", "Samsung Galaxy Buds4", Buds, GalaxyNew;
    Galaxy4Pro, "buds4-pro", "Samsung Galaxy Buds4 Pro", Buds, GalaxyNew;

    // ── Sony ──
    SonyXm4, "xm4", "Sony WH-1000XM4", Headphones, MdrV1;
    SonyXm6, "xm6", "Sony WH-1000XM6", Headphones, MdrV2;
    SonyCh520, "ch520", "Sony WH-CH520", Headphones, MdrV2;
    SonyCh720N, "ch720n", "Sony WH-CH720N", Headphones, MdrV2;

    // ── Soundcore ──
    SoundcoreQ30, "q30", "Soundcore Life Q30", Headphones, Soundcore;
    SoundcoreQ20i, "q20i", "Soundcore Q20i", Headphones, Soundcore;
    SoundcoreSpaceOne, "space-one", "Soundcore Space One", Headphones, Soundcore;
    SoundcoreSpace, "space-one-pro", "Soundcore Space One Pro", Headphones, Soundcore;
    SoundcoreSpace2, "space-2", "Soundcore Space 2", Headphones, Soundcore;
    SoundcoreLiberty, "liberty-4-pro", "Soundcore Liberty 4 Pro", Buds, Soundcore;
    SoundcoreLiberty5, "liberty-5", "Soundcore Liberty 5", Buds, Soundcore;

    // ── Bose ──
    BoseQc35, "qc35", "Bose QC35", Headphones, Bose;
    BoseQc45, "qc45", "Bose QC45", Headphones, Bose;
    BoseQc, "quietcomfort", "Bose QuietComfort Headphones", Headphones, Bose;

    // ── JBL ──
    JblTune230Nc, "tune230nc", "JBL TUNE230NC TWS", Buds, Jbl;
    JblWaveBuds2, "wave-buds-2", "JBL Wave Buds 2", Buds, Jbl;

    // ── Redmi ──
    RedmiBuds8Pro, "redmi-buds-8-pro", "REDMI Buds 8 Pro", Buds, Rcsp;
    RedmiBuds5, "redmi-5", "Redmi Buds 5", Buds, Rcsp;

    // ── realme ──
    RealmeBudsAir8Pro, "realme-buds-air-8-pro", "realme Buds Air 8 Pro", Buds, Realme;

    // ── OPPO ──
    OppoEncoAir3Pro, "enco-air3-pro", "OPPO Enco Air3 Pro", Buds, HeyMelody;

    // ── EarFun ──
    EarFunAirPro4, "air-pro-4", "EarFun Air Pro 4", Buds, EarFun;

    // ── TOZO ──
    TozoNc9Pro, "nc9-pro", "TOZO NC9 Pro", Buds, Tozo;
}

impl DeviceModel {
    pub fn is_ble(self) -> bool {
        matches!(
            self.protocol(),
            Protocol::Watch | Protocol::Jbl | Protocol::Tozo
        )
    }
    pub fn rfcomm_channel(self) -> Option<u8> {
        match self.protocol() {
            Protocol::Huawei(port) => Some(port),
            Protocol::Bose => Some(8),
            _ => None,
        }
    }
    pub fn single_cell(self) -> bool {
        self.form() != Form::Buds
    }
    pub fn listening_modes(self) -> bool {
        matches!(self, Self::CmfBuds2Pro | Self::CmfBuds)
    }
    pub fn presets(self) -> &'static [Equalizer] {
        use Equalizer::*;
        match self.protocol() {
            Protocol::NtLink(_) if self.listening_modes() => {
                &[Dirac, Pop, Rock, Classical, Electronic, Vocals]
            }
            Protocol::NtLink(_) if !matches!(self, Self::CmfHeadphonePro | Self::NothingEar1) => {
                &[Default, Bass, Treble, Vocals]
            }
            Protocol::MdrV2 if self != Self::SonyCh520 => &[Default, Bass, Treble],
            Protocol::Huawei(_) => match self {
                Self::HuaweiFreeBudsPro2 => &[Default, Bass, Treble],
                Self::HuaweiFreeBuds7 | Self::HuaweiFreeBudsPro5 => {
                    &[Default, Bass, Vocals, Classical]
                }
                Self::HuaweiFreeBuds5i
                | Self::HuaweiFreeBuds6i
                | Self::HuaweiFreeBuds7i
                | Self::HuaweiFreeBudsPro3
                | Self::HuaweiFreeBudsPro4
                | Self::HuaweiFreeBudsSe2
                | Self::HuaweiFreeClip
                | Self::HuaweiFreeBudsSe4
                | Self::HuaweiFreeClip2 => &[Default, Bass, Treble, Vocals],
                _ => &[],
            },
            _ => &[],
        }
    }
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct DeviceCapabilities {
    pub battery: bool,
    pub anc: bool,
    pub noise_tuning: bool,
    /// Optional restrictions for devices with fewer than three noise settings.
    pub noise_modes: Option<&'static [super::NoiseControlMode]>,
    pub equalizer: bool,
    pub ultra_bass: bool,
    pub low_latency: bool,
    pub codec: bool,
    pub tap_bindings: bool,
    pub watch: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Equalizer {
    Default,
    Bass,
    Treble,
    Dirac,
    Rock,
    Electronic,
    Pop,
    Vocals,
    Classical,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Battery,
    ReadEq,
    ReadAnc,
    Anc(super::NoiseControlMode),
    Tune(NoiseTuning),
    Eq(Equalizer),
    Bass(bool),
    Latency(bool),
    ReadLatency,
    ReadCodec,
    Codec(super::AudioCodec),
    ReadTapBindings,
    TapBinding(super::TapBinding),
    Sync([u8; 8]),
    Notify(u32),
}
/// Manual ANC uses human-facing levels; transparency uses the three preset IDs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NoiseTuning {
    Anc(u8),
    Adaptive,
    Transparency(u8),
}
impl NoiseTuning {
    pub fn mode(self) -> super::NoiseControlMode {
        match self {
            Self::Anc(_) | Self::Adaptive => super::NoiseControlMode::On,
            Self::Transparency(_) => super::NoiseControlMode::Transparency,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Report {
    Battery(super::BatteryInfo),
    Anc(super::NoiseControlMode),
    Tuned(NoiseTuning),
    Eq(Equalizer),
    Bass(bool),
    Latency(bool),
    Codec(super::CodecInfo),
    /// The SET was acknowledged; the buds restart. Read state on a fresh session.
    CodecPending(super::AudioCodec),
    TapBindings(Vec<super::TapBinding>),
    Ack,
}
impl DeviceCapabilities {
    pub fn supports(self, op: Command) -> bool {
        use Command::*;
        match op {
            Battery => self.battery,
            ReadAnc => self.anc,
            Anc(mode) => self.anc && self.noise_modes.is_none_or(|modes| modes.contains(&mode)),
            Tune(tuning) => {
                self.noise_tuning
                    && matches!(
                        tuning,
                        NoiseTuning::Anc(1..=20)
                            | NoiseTuning::Adaptive
                            | NoiseTuning::Transparency(0..=2)
                    )
            }
            ReadEq | Eq(_) => self.equalizer,
            Bass(_) => self.ultra_bass,
            ReadLatency | Latency(_) => self.low_latency,
            ReadCodec | Codec(_) => self.codec,
            ReadTapBindings | TapBinding(_) => self.tap_bindings,
            Sync(_) | Notify(_) => self.watch,
        }
    }
}