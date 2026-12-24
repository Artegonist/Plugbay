//! Контракты транспорта. Обнаружение BLE и Classic RFCOMM независимы.
use plugbay_core::DeviceId;
use std::{future::Future, io};

pub enum RfcommEndpoint {
    Channel(u8),
    SdpService(u128),
}

pub trait BleTransport: Send {
    fn connect(&mut self, id: &DeviceId) -> impl Future<Output = io::Result<()>> + Send;
    fn write(
        &mut self,
        characteristic: u128,
        value: &[u8],
    ) -> impl Future<Output = io::Result<()>> + Send;
    fn subscribe(&mut self, characteristic: u128) -> impl Future<Output = io::Result<()>> + Send;
    fn notification(&mut self) -> impl Future<Output = io::Result<(u128, Vec<u8>)>> + Send;
}

pub trait RfcommTransport: Send {
    fn connect(
        &mut self,
        id: &DeviceId,
        endpoint: RfcommEndpoint,
    ) -> impl Future<Output = io::Result<()>> + Send;
    fn write_all(&mut self, frame: &[u8]) -> impl Future<Output = io::Result<()>> + Send;
    fn read(&mut self, buffer: &mut [u8]) -> impl Future<Output = io::Result<usize>> + Send;
}

mod mock;
pub use mock::MockTransport;
