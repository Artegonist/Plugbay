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
    Latency(DeviceId),
    Codec(DeviceId),
    Taps(DeviceId),
    Sync(DeviceId),
    Notification(DeviceId),
    Simulation(DeviceId),
    Scan,
    Refresh,
}
fn control(action: &Action) -> Option<Control> {
    Some(match action {
        Action::Scan => Control::Scan,
        Action::Refresh => Control::Refresh,
        Action::Connect(id) | Action::Disconnect(id) => Control::Connection(id.clone()),
        Action::Simulate(id, _) => Control::Simulation(id.clone()),
        Action::Request(id, op) => match op {
            Command::Battery => Control::Battery(id.clone()),
            Command::Anc(_) | Command::ReadAnc | Command::Tune(_) => Control::Noise(id.clone()),
            Command::Eq(_) | Command::ReadEq => Control::Eq(id.clone()),
            Command::Latency(_) | Command::ReadLatency => Control::Latency(id.clone()),
            Command::Codec(_) | Command::ReadCodec => Control::Codec(id.clone()),
            Command::TapBinding(_) | Command::ReadTapBindings => Control::Taps(id.clone()),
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
        if let Action::Connect(id)
        | Action::Disconnect(id)
        | Action::Request(id, _)
        | Action::Level(id, ..)
        | Action::Simulate(id, _) = action
            && self.simulating(id)
        {
            return true;
        }
        if let Action::Request(id, _) | Action::Level(id, ..) | Action::Simulate(id, _) = action
            && self.0.contains(&Control::Connection(id.clone()))
        {
            return true;
        }
        control(action).is_some_and(|key| self.0.contains(&key))
    }
    pub fn simulating(&self, id: &DeviceId) -> bool {
        self.0.contains(&Control::Simulation(id.clone()))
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
    #[test]
    fn realme_writes_reserve_their_readbacks_until_completion() {
        let mut busy = Pending::default();
        let id = DeviceId("realme".into());
        for (write, read) in [
            (Command::Latency(true), Command::ReadLatency),
            (
                Command::Codec(plugbay_core::AudioCodec::LhdcV5),
                Command::ReadCodec,
            ),
            (
                Command::TapBinding(plugbay_core::TapBinding {
                    side: plugbay_core::EarbudSide::Left,
                    gesture: plugbay_core::TapGesture::Triple,
                    action: plugbay_core::TapAction::GameMode,
                }),
                Command::ReadTapBindings,
            ),
        ] {
            let action = Action::Request(id.clone(), write);
            busy.begin(&action);
            assert!(busy.blocks(&Action::Request(id.clone(), read)));
            busy.complete(&action);
            assert!(!busy.blocks(&Action::Request(id.clone(), read)));
        }
    }
    #[test]
    fn simulation_reserves_only_its_device_until_completion() {
        let mut busy = Pending::default();
        let id = DeviceId("first".into());
        let scenario = Action::Simulate(id.clone(), MockScenario::SlowResponse);
        busy.begin(&scenario);
        for action in [
            Action::Simulate(id.clone(), MockScenario::Disconnect),
            Action::Request(id.clone(), Command::Battery),
            Action::Request(id.clone(), Command::Anc(Noise::Off)),
            Action::Request(id.clone(), Command::Eq(Equalizer::Bass)),
            Action::Level(id.clone(), 0, 20),
            Action::Disconnect(id.clone()),
            Action::Connect(id.clone()),
        ] {
            assert!(busy.blocks(&action));
        }
        let other = Action::Request(DeviceId("other".into()), Command::Battery);
        assert!(!busy.blocks(&other));
        busy.begin(&other);
        busy.complete(&other);
        assert!(busy.simulating(&id));
        assert!(!busy.blocks(&Action::Scan));
        busy.complete(&scenario);
        assert!(!busy.simulating(&id));
        assert!(!busy.blocks(&scenario));
        assert!(!busy.blocks(&Action::Connect(id.clone())));
        busy.begin(&Action::Connect(id));
        assert!(busy.blocks(&scenario));
    }
}
