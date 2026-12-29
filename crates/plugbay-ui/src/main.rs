use clap::{Parser, Subcommand, ValueEnum};
use plugbay_bt::{Action, DeviceManager};
use plugbay_core::{Connection, NoiseControlMode};
use serde::Serialize;
use std::process::ExitCode;

#[cfg(feature = "gui")]
pub mod design_tokens;
#[cfg(feature = "gui")]
mod gui;
#[cfg(feature = "gui")]
mod settings;
#[cfg(feature = "gui")]
mod theme;

#[derive(Parser)]
#[command(
    name = "plugbay",
    version,
    about = "Plugbay — центр управления устройствами"
)]
struct Args {
    /// Использовать демонстрационные устройства в памяти
    #[arg(long, global = true)]
    mock: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Экспериментально: проверить JSON Plugbay / FMC Companion без сохранения
    Companion {
        file: std::path::PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Экспериментально: прочитать экспорт Gadgetbridge без Bluetooth и сохранения
    Gadgetbridge {
        /// Database export (.db) с данными CMF Watch Pro 2
        file: std::path::PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Показать состояние без запуска окна
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Изменить режим шумоподавления в текущем процессе
    Anc {
        mode: Mode,
        /// ID устройства из status --json
        #[arg(long, default_value = "mock-freebuds")]
        device: String,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Mode {
    Off,
    On,
    Transparency,
}
impl From<Mode> for NoiseControlMode {
    fn from(value: Mode) -> Self {
        match value {
            Mode::Off => Self::Off,
            Mode::On => Self::On,
            Mode::Transparency => Self::Transparency,
        }
    }
}

#[derive(Serialize)]
struct Status {
    mock: bool,
    text: String,
    tooltip: String,
    #[serde(flatten)]
    snapshot: plugbay_core::Snapshot,
}

fn status(mock: &DeviceManager) -> Status {
    let snapshot = mock.snapshot.clone();
    let text = snapshot
        .devices
        .iter()
        .find(|d| d.connection == Connection::Connected)
        .and_then(|d| d.battery.device)
        .map_or_else(|| "—".into(), |n| format!("{n}%"));
    let tooltip = snapshot
        .devices
        .iter()
        .map(|d| {
            format!(
                "{}: {}",
                d.model.name(),
                d.battery
                    .device
                    .map_or_else(|| "—".into(), |x| format!("{x}%"))
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    Status {
        mock: true,
        text: format!("Demo {text}"),
        tooltip,
        snapshot,
    }
}

fn run(args: Args) -> Result<(), String> {
    if let Some(Command::Companion { file, json }) = &args.command {
        if std::fs::metadata(file)
            .map_err(|_| "Не удалось открыть JSON Companion")?
            .len()
            > 2 * 1024 * 1024
        {
            return Err("Пакет Companion больше 2 МБ".into());
        }
        let data = std::fs::read(file).map_err(|_| "Не удалось прочитать JSON Companion")?;
        let history = plugbay_history::inspect_companion(&data)?;
        if *json {
            println!(
                "{}",
                serde_json::to_string(&history).map_err(|e| e.to_string())?
            );
        } else {
            println!(
                "Plugbay Companion · Экспериментально: {} источников",
                history.watches.len()
            );
        }
        return Ok(());
    }
    if let Some(Command::Gadgetbridge { file, json }) = &args.command {
        let history = plugbay_history::inspect(file)?;
        if *json {
            println!(
                "{}",
                serde_json::to_string(&history).map_err(|e| e.to_string())?
            );
        } else {
            println!("Gadgetbridge · Экспериментально");
            for watch in history.watches {
                println!(
                    "{}: {} записей; пропущено {}",
                    watch.name, watch.records, watch.skipped
                );
            }
        }
        return Ok(());
    }
    #[cfg(feature = "gui")]
    if args.command.is_none() {
        return gui::run(args.mock);
    }
    if !args.mock {
        return Err("Для CLI укажите --mock. Физические устройства подключаются в окне.".into());
    }
    let mut mock = DeviceManager::new(true).map_err(|e| e.to_string())?;
    match args.command {
        Some(Command::Gadgetbridge { .. } | Command::Companion { .. }) => unreachable!(),
        Some(Command::Status { json: false }) => {
            println!("Демонстрация\n{}", status(&mock).tooltip)
        }
        Some(Command::Status { json: true }) => println!(
            "{}",
            serde_json::to_string(&status(&mock)).map_err(|e| e.to_string())?
        ),
        Some(Command::Anc { mode, device }) => {
            let id = plugbay_core::DeviceId(device);
            mock.apply(Action::Request(id, plugbay_core::Command::Anc(mode.into())))
                .map_err(|e| e.to_string())?;
            println!(
                "{}",
                serde_json::to_string(&status(&mock)).map_err(|e| e.to_string())?
            );
        }
        None => {
            return Err("Сборка без окна. Укажите status --json или anc <режим>.".into());
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("plugbay: {e}");
            ExitCode::FAILURE
        }
    }
}
