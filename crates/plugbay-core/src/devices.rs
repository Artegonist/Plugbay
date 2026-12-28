use serde::Serialize;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub enum DeviceModel {
    HuaweiFreeBuds5i,
    CmfBuds2Pro,
    CmfWatch2Pro,
    NothingEar2,
    NothingEarA,
    NothingEar2024,
    BatteryService,
    SonyXm4,
    SonyXm5,
    SoundcoreQ30,
    SoundcoreSpace,
    SoundcoreLiberty,
    GalaxyBuds,
    AppleContinuity,
}
impl DeviceModel {
    pub fn name(self) -> &'static str {
        use DeviceModel::*;
        match self {
            HuaweiFreeBuds5i => "HUAWEI FreeBuds 5i",
            CmfBuds2Pro => "CMF Buds Pro 2",
            CmfWatch2Pro => "CMF Watch Pro 2",
            NothingEar2 => "Nothing Ear (2)",
            NothingEarA => "Nothing Ear (a)",
            NothingEar2024 => "Nothing Ear",
            BatteryService => "BLE Battery Service",
            SonyXm4 => "Sony WH-1000XM4",
            SonyXm5 => "Sony WH-1000XM5",
            SoundcoreQ30 => "Soundcore Q30",
            SoundcoreSpace => "Soundcore Space",
            SoundcoreLiberty => "Soundcore Liberty",
            GalaxyBuds => "Samsung Galaxy Buds+",
            AppleContinuity => "AirPods / Beats",
        }
    }
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct DeviceCapabilities {
    pub battery: bool,
    pub anc: bool,
    pub equalizer: bool,
    pub ultra_bass: bool,
    pub low_latency: bool,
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
    Eq(Equalizer),
    Bass(bool),
    Latency(bool),
    Sync([u8; 8]),
    Notify(u32),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Report {
    Battery(super::BatteryInfo),
    Anc(super::NoiseControlMode),
    Eq(Equalizer),
    Bass(bool),
    Latency(bool),
    Ack,
}
impl DeviceCapabilities {
    pub fn supports(self, op: Command) -> bool {
        use Command::*;
        match op {
            Battery => self.battery,
            ReadAnc | Anc(_) => self.anc,
            ReadEq | Eq(_) => self.equalizer,
            Bass(_) => self.ultra_bass,
            Latency(_) => self.low_latency,
            Sync(_) | Notify(_) => self.watch,
        }
    }
}
