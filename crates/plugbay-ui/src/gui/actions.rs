//! A request owns one control until both the worker and the debouncer finish.
//! Other controls and devices stay usable even during a slow connection.
use super::*;
use std::collections::HashSet;

#[derive(Debug, Hash, Eq, PartialEq)]
enum Control {
    Connection(DeviceId),
    Battery(DeviceId),
    Noise(DeviceId),
    Eq(DeviceId),
    Sync(DeviceId),
    Notification(DeviceId),
    Scan,
    Refresh,
}
fn control(action: &Action) -> Option<Control> {
    Some(match action {
        Action::Scan => Control::Scan,
        Action::Refresh => Control::Refresh,
        Action::Connect(id) | Action::Disconnect(id) => Control::Connection(id.clone()),
        Action::Request(id, op) => match op {
            Command::Battery => Control::Battery(id.clone()),
            Command::Anc(_) | Command::ReadAnc => Control::Noise(id.clone()),
            Command::Eq(_) | Command::ReadEq => Control::Eq(id.clone()),
            Command::Sync(_) => Control::Sync(id.clone()),
            Command::Notify(_) => Control::Notification(id.clone()),
            _ => return None,
        },
        Action::Level(..) => return None,
    })
}
#[derive(Default)]
pub(super) struct Pending(HashSet<Control>);
impl Pending {
    pub fn any(&self) -> bool {
        !self.0.is_empty()
    }
    pub fn blocks(&self, action: &Action) -> bool {
        if let Action::Request(id, _) | Action::Level(id, ..) = action
            && self.0.contains(&Control::Connection(id.clone()))
        {
            return true;
        }
        control(action).is_some_and(|key| self.0.contains(&key))
    }
    pub fn begin(&mut self, action: &Action) {
        if let Some(key) = control(action) {
            self.0.insert(key);
        }
    }
    pub fn complete(&mut self, action: &Action) {
        if let Some(key) = control(action) {
            self.0.remove(&key);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_action_per_control_until_completion() {
        let mut busy = Pending::default();
        let id = DeviceId("first".into());
        let send = Action::Request(id.clone(), Command::Notify(10));
        busy.begin(&send);
        assert!(busy.blocks(&Action::Request(id.clone(), Command::Notify(11))));
        assert!(!busy.blocks(&Action::Request(id.clone(), Command::Battery)));
        assert!(!busy.blocks(&Action::Request(
            DeviceId("other".into()),
            Command::Notify(10)
        )));
        busy.complete(&send);
        assert!(!busy.blocks(&send));
        busy.begin(&Action::Connect(id.clone()));
        assert!(busy.blocks(&Action::Disconnect(id)));
        busy.begin(&Action::Scan);
        assert!(busy.blocks(&Action::Scan));
    }
}
