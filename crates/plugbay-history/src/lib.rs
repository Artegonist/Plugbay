//! Experimental Gadgetbridge and Companion history imports. No Bluetooth or network access.
//! Only whitelisted measurements and source metadata are retained.
mod battery;
mod companion;
mod gadgetbridge;
mod model;
mod storage;

pub use battery::BatteryCache;
pub use companion::{
    CompanionSnapshot, PreparedCompanion, import_companion, inspect_companion,
    valid_installation_id,
};
pub use gadgetbridge::inspect;
pub use model::{Dashboard, Day, Reading, Sleep, Watch};
pub use storage::{import, load, read_companion_file};

pub type Result<T> = std::result::Result<T, String>;
