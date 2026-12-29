//! Experimental Gadgetbridge and Companion history imports. No Bluetooth or network access.
//! Only whitelisted measurements and source metadata are retained.
mod companion;
mod gadgetbridge;
mod model;
mod storage;

pub use companion::{CompanionSnapshot, import_companion, inspect_companion};
pub use gadgetbridge::inspect;
pub use model::{Dashboard, Day, Reading, Sleep, Watch};
pub use storage::{import, load};

pub type Result<T> = std::result::Result<T, String>;
