use chrono::{DateTime, Days, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Dashboard {
    pub experimental: bool,
    pub watches: Vec<Watch>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Watch {
    pub name: String,
    pub source: String,
    pub phone_days: bool,
    pub imported_at: i64,
    pub latest_measurement: i64,
    pub steps: Option<Reading>,
    pub heart_rate: Option<Reading>,
    pub battery: Option<Reading>,
    pub sleep: Option<Sleep>,
    pub days: Vec<Day>,
    pub records: usize,
    pub skipped: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reading {
    /// Unix milliseconds, including when the source stores seconds.
    pub timestamp: i64,
    pub value: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Day {
    pub date: String,
    /// Last observed cumulative counter for this local day, never a sum.
    pub steps: Option<u32>,
    pub heart_rate: Option<u32>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Sleep {
    pub start: i64,
    pub end: i64,
    /// Union of known asleep stages, clipped to the session. Missing stages are unknown.
    pub recorded_seconds: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct DeviceHistory {
    pub id: String,
    pub name: String,
    pub imported_at: i64,
    pub steps: Vec<Reading>,
    pub heart_rate: Vec<Reading>,
    pub battery: Vec<Reading>,
    pub sleep_stages: Vec<Stage>,
    pub sleep_sessions: Vec<Interval>,
    pub skipped: usize,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub day_totals: Vec<DailyTotal>,
    #[serde(default)]
    pub generated_at: Option<i64>,
    #[serde(default)]
    pub time_zone: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct DailyTotal {
    pub date: String,
    pub steps: u32,
    pub measured_at: i64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(crate) struct Interval {
    pub start: i64,
    pub end: i64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(crate) struct Stage {
    pub interval: Interval,
    pub kind: u8,
}

fn date(timestamp: i64) -> Option<NaiveDate> {
    Some(
        DateTime::from_timestamp_millis(timestamp)?
            .with_timezone(&Local)
            .date_naive(),
    )
}

impl DeviceHistory {
    pub fn records(&self) -> usize {
        self.steps.len()
            + self.heart_rate.len()
            + self.battery.len()
            + self.sleep_stages.len()
            + self.sleep_sessions.len()
            + self.day_totals.len()
    }

    pub fn summary(&self) -> Watch {
        let zone = self
            .time_zone
            .as_ref()
            .and_then(|z| z.parse::<chrono_tz::Tz>().ok());
        let day_of = |timestamp| {
            zone.and_then(|z| {
                DateTime::from_timestamp_millis(timestamp).map(|t| t.with_timezone(&z).date_naive())
            })
            .or_else(|| date(timestamp))
        };
        let latest = |values: &[Reading]| values.iter().max_by_key(|v| v.timestamp).copied();
        let steps = self
            .day_totals
            .iter()
            .max_by_key(|d| d.measured_at)
            .map(|d| Reading {
                timestamp: d.measured_at,
                value: d.steps,
            })
            .or_else(|| latest(&self.steps));
        let heart_rate = latest(&self.heart_rate);
        let battery = latest(&self.battery);
        let sleep = self
            .sleep_sessions
            .iter()
            .max_by_key(|v| v.end)
            .map(|session| {
                let mut events = BTreeMap::<i64, (i32, i32)>::new();
                for stage in &self.sleep_stages {
                    let start = stage.interval.start.max(session.start);
                    let end = stage.interval.end.min(session.end);
                    if start >= end {
                        continue;
                    }
                    // CMF: 1=deep, 2=light, 3=REM, 4=awake. Awake takes precedence
                    // over overlapping asleep records; gaps never count as sleep.
                    if stage.kind == 4 {
                        events.entry(start).or_default().1 += 1;
                        events.entry(end).or_default().1 -= 1;
                    } else if (1..=3).contains(&stage.kind) {
                        events.entry(start).or_default().0 += 1;
                        events.entry(end).or_default().0 -= 1;
                    }
                }
                let mut total = 0;
                let (mut asleep, mut awake, mut previous) = (0, 0, session.start);
                for (&timestamp, &(sleep_delta, awake_delta)) in &events {
                    if asleep > 0 && awake == 0 {
                        total += timestamp - previous;
                    }
                    asleep += sleep_delta;
                    awake += awake_delta;
                    previous = timestamp;
                }
                Sleep {
                    start: session.start,
                    end: session.end,
                    recorded_seconds: (!events.is_empty()).then_some((total / 1000) as u64),
                }
            });
        let latest_measurement = [steps, heart_rate, battery]
            .into_iter()
            .flatten()
            .map(|v| v.timestamp)
            .chain(self.sleep_sessions.iter().map(|s| s.end))
            .chain(self.sleep_stages.iter().map(|s| s.interval.end))
            .max()
            .unwrap_or(0);
        let mut values = BTreeMap::<NaiveDate, (Option<Reading>, Option<Reading>)>::new();
        for (readings, is_steps) in [(&self.steps, true), (&self.heart_rate, false)] {
            for reading in readings {
                if let Some(day) = day_of(reading.timestamp) {
                    let slots = values.entry(day).or_default();
                    let slot = if is_steps { &mut slots.0 } else { &mut slots.1 };
                    if slot.is_none_or(|old| old.timestamp <= reading.timestamp) {
                        *slot = Some(*reading);
                    }
                }
            }
        }
        let mut days = Vec::new();
        for day in &self.day_totals {
            if let Ok(date) = NaiveDate::parse_from_str(&day.date, "%Y-%m-%d") {
                values.entry(date).or_default().0 = Some(Reading {
                    timestamp: day.measured_at,
                    value: day.steps,
                });
            }
        }
        let last_day = values
            .keys()
            .copied()
            .chain(day_of(latest_measurement))
            .max();
        if let Some(last) = last_day {
            for ago in (0..7).rev() {
                if let Some(day) = last.checked_sub_days(Days::new(ago)) {
                    let (steps, heart_rate) = values.get(&day).copied().unwrap_or_default();
                    days.push(Day {
                        date: day.to_string(),
                        steps: steps.map(|s| s.value),
                        heart_rate: heart_rate.map(|s| s.value),
                    });
                }
            }
        }
        Watch {
            name: self.name.clone(),
            source: self.source.clone().unwrap_or_else(|| "Gadgetbridge".into()),
            phone_days: self.source.is_some(),
            imported_at: self.imported_at,
            latest_measurement,
            steps,
            heart_rate,
            battery,
            sleep,
            days,
            records: self.records(),
            skipped: self.skipped,
        }
    }
}
