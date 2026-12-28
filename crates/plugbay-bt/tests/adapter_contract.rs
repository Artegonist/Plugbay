//! End-to-end public API test. No platform Bluetooth library or display required.
use plugbay_bt::{
    Action, Controller, MockTransport, Transport, TransportError,
    adapter::{RadioAdapter, Scan},
};
use plugbay_core::{Command, Connection, DeviceId, DeviceModel, Equalizer, NoiseControlMode};
use std::{
    io,
    sync::{Arc, Condvar, Mutex},
};

fn id() -> DeviceId {
    DeviceId("adapter:1".into())
}

struct Adapter {
    first: bool,
}
impl RadioAdapter for Adapter {
    fn scan(&mut self) -> Scan {
        Scan {
            classic: Ok(vec![(id(), DeviceModel::NothingEarA)]),
            ble: Ok(vec![]),
        }
    }
    fn open(&mut self, device: &DeviceId, model: DeviceModel) -> io::Result<Box<dyn Transport>> {
        assert_eq!(device, &id());
        Ok(Box::new(Link {
            peer: MockTransport::new(model, [40, 50, 60]),
            fail_refresh: std::mem::take(&mut self.first),
            reads: 0,
        }))
    }
}
struct Link {
    peer: MockTransport,
    fail_refresh: bool,
    reads: usize,
}
impl Transport for Link {
    fn write(&mut self, frame: &[u8]) -> io::Result<()> {
        self.peer.write(frame)
    }
    fn read(&mut self) -> io::Result<Vec<u8>> {
        self.reads += 1;
        if self.fail_refresh && self.reads > 3 {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.peer.read()
    }
}

#[test]
fn transport_timeout_is_published_before_completion_and_allows_reconnect() {
    let worker = Controller::spawn_with(|| Adapter { first: true });
    let run = |action| worker.send(action).unwrap().blocking_recv().unwrap();
    run(Action::Scan).unwrap();
    assert_eq!(
        worker.store.snapshot().devices[0].connection,
        Connection::Nearby
    );
    run(Action::Connect(id())).unwrap();
    assert_eq!(worker.store.snapshot().devices[0].battery.device, Some(40));
    assert!(matches!(
        run(Action::Refresh),
        Err(TransportError::Timeout(_))
    ));
    let snap = worker.store.snapshot();
    assert_eq!(snap.devices[0].connection, Connection::Disconnected);
    assert!(snap.error.is_some());
    run(Action::Connect(id())).unwrap();
    run(Action::Refresh).unwrap();
    assert!(matches!(
        run(Action::Level(id(), 0, 33)),
        Err(TransportError::Unsupported(_))
    ));
    run(Action::Request(id(), Command::Eq(Equalizer::Bass))).unwrap();
    let snap = worker.store.snapshot();
    assert!(snap.error.is_none());
    assert_eq!(snap.devices[0].eq, Some(Equalizer::Bass));
    assert_eq!(snap.devices[0].battery.left, Some(40));
}

#[test]
fn all_profiles_survive_a_round_trip_without_cross_talk() {
    let worker = Controller::spawn(true);
    let run = |action| {
        worker
            .send(action)
            .unwrap()
            .blocking_recv()
            .unwrap()
            .unwrap()
    };
    run(Action::Scan);
    let initial = worker.store.snapshot();
    assert_eq!(initial.devices.len(), 7);
    for (i, d) in initial.devices.iter().enumerate() {
        let id = d.id.clone();
        run(Action::Disconnect(id.clone()));
        run(Action::Connect(id.clone()));
        run(Action::Level(id.clone(), 0, i as u8));
        if d.capabilities.watch {
            run(Action::Request(id, Command::Notify(123)));
        } else {
            let eq = if d.model == DeviceModel::CmfBuds2Pro {
                Equalizer::Pop
            } else {
                Equalizer::Treble
            };
            run(Action::Request(id.clone(), Command::Eq(eq)));
            run(Action::Request(
                id,
                Command::Anc(NoiseControlMode::Transparency),
            ));
        }
    }
    run(Action::Refresh);
    for (i, d) in worker.store.snapshot().devices.iter().enumerate() {
        assert_eq!(d.battery.left.or(d.battery.device), Some(i as u8));
        if d.capabilities.anc {
            assert_eq!(d.anc, Some(NoiseControlMode::Transparency));
            assert_eq!(
                d.eq,
                Some(if d.model == DeviceModel::CmfBuds2Pro {
                    Equalizer::Pop
                } else {
                    Equalizer::Treble
                })
            );
        }
    }
}

struct BlockingScan(Arc<(Mutex<(bool, bool)>, Condvar)>);
impl RadioAdapter for BlockingScan {
    fn scan(&mut self) -> Scan {
        let (state, ready) = &*self.0;
        let mut state = state.lock().unwrap();
        state.0 = true;
        ready.notify_all();
        while !state.1 {
            state = ready.wait(state).unwrap();
        }
        Scan {
            classic: Ok(vec![]),
            ble: Ok(vec![]),
        }
    }

    fn open(&mut self, _: &DeviceId, _: DeviceModel) -> io::Result<Box<dyn Transport>> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[test]
fn command_queue_rejects_overflow_and_accepts_work_after_drain() {
    let gate = Arc::new((Mutex::new((false, false)), Condvar::new()));
    let worker = Controller::spawn_with({
        let gate = gate.clone();
        move || BlockingScan(gate)
    });

    let running = worker.send(Action::Scan).unwrap();
    {
        let (state, ready) = &*gate;
        let mut state = state.lock().unwrap();
        while !state.0 {
            state = ready.wait(state).unwrap();
        }
    }

    let queued: Vec<_> = (0..16)
        .map(|_| worker.send(Action::Scan).unwrap())
        .collect();
    assert_eq!(
        worker.send(Action::Scan).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );

    {
        let (state, ready) = &*gate;
        state.lock().unwrap().1 = true;
        ready.notify_all();
    }
    running.blocking_recv().unwrap().unwrap();
    for completion in queued {
        completion.blocking_recv().unwrap().unwrap();
    }
    worker
        .send(Action::Scan)
        .unwrap()
        .blocking_recv()
        .unwrap()
        .unwrap();
}
