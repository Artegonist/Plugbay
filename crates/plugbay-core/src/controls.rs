//! Typed sound and tap controls; wire values belong to each protocol.
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioCodec {
    Sbc,
    Aac,
    LhdcV5,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CodecInfo {
    /// Earbud-reported codec for this host link.
    pub current: AudioCodec,
    pub available: Vec<AudioCodec>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EarbudSide {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TapGesture {
    Double,
    Triple,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TapAction {
    Disabled,
    PlayPause,
    VoiceAssistant,
    PreviousTrack,
    NextTrack,
    GameMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct TapBinding {
    pub side: EarbudSide,
    pub gesture: TapGesture,
    pub action: TapAction,
}
