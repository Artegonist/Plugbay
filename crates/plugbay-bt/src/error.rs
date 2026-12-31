use std::{error::Error, fmt, io};

/// The wire drivers use `io::Result`. Keep their original error (including the
/// native backend error, when present) while giving callers a stable diagnosis.
#[derive(Debug)]
pub enum TransportError {
    PermissionDenied(io::Error),
    AdapterOff(io::Error),
    AdapterUnavailable(io::Error),
    Timeout(io::Error),
    DeviceRejected(io::Error),
    Protocol(io::Error),
    DeviceNotFound(io::Error),
    Disconnected(io::Error),
    Unsupported(io::Error),
    Other(io::Error),
    Usb(io::Error),
    Scan { classic: Box<Self>, ble: Box<Self> },
}

impl From<io::ErrorKind> for TransportError {
    fn from(kind: io::ErrorKind) -> Self {
        io::Error::from(kind).into()
    }
}

impl From<io::Error> for TransportError {
    fn from(error: io::Error) -> Self {
        use io::ErrorKind::*;
        match error.kind() {
            PermissionDenied => Self::PermissionDenied(error),
            NetworkDown => Self::AdapterOff(error),
            AddrNotAvailable => Self::AdapterUnavailable(error),
            TimedOut => Self::Timeout(error),
            ConnectionRefused => Self::DeviceRejected(error),
            InvalidData => Self::Protocol(error),
            NotFound => Self::DeviceNotFound(error),
            BrokenPipe | ConnectionReset | ConnectionAborted | NotConnected | UnexpectedEof => {
                Self::Disconnected(error)
            }
            Unsupported => Self::Unsupported(error),
            _ => Self::Other(error),
        }
    }
}

impl TransportError {
    /// Stable, non-localized diagnostics. Never includes the adapter's text or address.
    pub fn code(&self) -> &'static str {
        match self {
            Self::PermissionDenied(_) => "bt.permission_denied",
            Self::AdapterOff(_) => "bt.adapter_off",
            Self::AdapterUnavailable(_) => "bt.adapter_unavailable",
            Self::Timeout(_) => "bt.timeout",
            Self::DeviceRejected(_) => "bt.rejected",
            Self::Protocol(_) => "bt.protocol",
            Self::DeviceNotFound(_) => "bt.not_found",
            Self::Disconnected(_) => "bt.disconnected",
            Self::Unsupported(_) => "bt.unsupported",
            Self::Usb(e) => match e.kind() {
                io::ErrorKind::NotFound => "usb.not_found",
                io::ErrorKind::TimedOut => "usb.timeout",
                io::ErrorKind::PermissionDenied => "usb.permission_denied",
                io::ErrorKind::InvalidData => "usb.invalid_data",
                io::ErrorKind::BrokenPipe
                | io::ErrorKind::ConnectionReset
                | io::ErrorKind::ConnectionAborted
                | io::ErrorKind::NotConnected
                | io::ErrorKind::UnexpectedEof => "usb.disconnected",
                _ => "usb.io",
            },
            Self::Other(_) => "bt.io",
            Self::Scan { .. } => "bt.scan",
        }
    }

    /// Only these messages enter the UI and activity log, never raw OS data.
    pub fn message(&self) -> String {
        match self {
            Self::PermissionDenied(_) => {
                "Нет разрешения на доступ к Bluetooth. Разрешите доступ в настройках системы"
            }
            Self::AdapterOff(_) => {
                "Адаптер Bluetooth выключен. Включите Bluetooth в настройках системы"
            }
            Self::AdapterUnavailable(_) => "Адаптер Bluetooth не найден",
            Self::Timeout(_) => "Истекло время ожидания ответа Bluetooth",
            Self::DeviceRejected(_) => "Устройство отклонило запрос. Проверьте сопряжение",
            Self::Protocol(_) => "Ошибка протокола: неожиданный ответ устройства",
            Self::DeviceNotFound(_) => "Устройство не найдено. Повторите поиск",
            Self::Disconnected(_) => "Соединение с устройством закрыто",
            Self::Unsupported(_) => "Операция не поддерживается",
            Self::Usb(e) => match e.kind() {
                io::ErrorKind::NotFound => "USB-гарнитура не найдена. Повторите поиск",
                io::ErrorKind::TimedOut => "HeadsetControl не ответил за 5 секунд",
                io::ErrorKind::PermissionDenied => "Нет доступа к USB-гарнитуре",
                io::ErrorKind::BrokenPipe
                | io::ErrorKind::ConnectionReset
                | io::ErrorKind::ConnectionAborted
                | io::ErrorKind::NotConnected
                | io::ErrorKind::UnexpectedEof => "Чтение USB-гарнитуры прервано",
                _ => "Не удалось прочитать данные USB через HeadsetControl",
            },
            Self::Other(_) => "Ошибка Bluetooth. Проверьте адаптер и системную службу Bluetooth",
            Self::Scan { classic, ble } => {
                return format!(
                    "Bluetooth Classic: {} · BLE: {}",
                    classic.message(),
                    ble.message()
                );
            }
        }
        .into()
    }

    pub(crate) fn link_lost(&self) -> bool {
        matches!(
            self,
            Self::Usb(_)
                | Self::Disconnected(_)
                | Self::AdapterOff(_)
                | Self::AdapterUnavailable(_)
                | Self::DeviceNotFound(_)
        )
    }
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Scan { classic, ble } => write!(f, "Bluetooth Classic: {classic} · BLE: {ble}"),
            _ => write!(f, "{}: {}", self.message(), self.cause()),
        }
    }
}

impl Error for TransportError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.cause())
    }
}

impl TransportError {
    fn cause(&self) -> &(dyn Error + 'static) {
        match self {
            Self::PermissionDenied(e)
            | Self::AdapterOff(e)
            | Self::AdapterUnavailable(e)
            | Self::Timeout(e)
            | Self::DeviceRejected(e)
            | Self::Protocol(e)
            | Self::DeviceNotFound(e)
            | Self::Disconnected(e)
            | Self::Unsupported(e)
            | Self::Usb(e)
            | Self::Other(e) => match e.get_ref() {
                Some(cause) => cause,
                None => e,
            },
            Self::Scan { classic, .. } => classic.as_ref(),
        }
    }
}
