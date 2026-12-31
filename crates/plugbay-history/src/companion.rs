use crate::{
    Dashboard, Result,
    model::{DailyTotal, DeviceHistory, Interval, Reading, Stage},
    storage,
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub const MAX_BODY: usize = 2 * 1024 * 1024;
const MIN_TIME: i64 = 946_684_800_000;
const MAX_TIME: i64 = 4_102_444_800_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompanionSnapshot {
    pub version: u8,
    pub installation_id: String,
    pub generated_at: i64,
    pub source: Source,
    pub period: Period,
    #[serde(default)]
    pub days: Vec<DailySteps>,
    #[serde(default)]
    pub heart_rate: Vec<Reading>,
    #[serde(default)]
    pub sleep_stages: Vec<SleepStage>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub platform: String,
    pub app_id: String,
    pub name: String,
    pub transport: String,
    pub time_zone: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Period {
    pub start: i64,
    pub end: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DailySteps {
    pub date: String,
    pub steps: u32,
    pub measured_at: i64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SleepStage {
    pub start: i64,
    pub end: i64,
    pub kind: u8,
}

fn valid_text(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}
fn time(value: i64) -> bool {
    (MIN_TIME..MAX_TIME).contains(&value)
}

/// Companion v1 uses a UUID in 8-4-4-4-12 form, independent of letter case.
pub fn valid_installation_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(index, b)| match index {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

impl CompanionSnapshot {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let (snapshot, _) = Self::validated(data)?;
        Ok(snapshot)
    }

    fn validated(data: &[u8]) -> Result<(Self, DeviceHistory)> {
        if data.len() > MAX_BODY {
            return Err("Пакет Companion больше 2 МБ".into());
        }
        let value: Self = serde_json::from_slice(data)
            .map_err(|_| "Некорректный JSON Plugbay Companion".to_string())?;
        let history = value.history()?;
        Ok((value, history))
    }

    fn history(&self) -> Result<DeviceHistory> {
        let bad = || "Неподдерживаемый или некорректный пакет Companion v1".to_string();
        let zone: chrono_tz::Tz = self.source.time_zone.parse().map_err(|_| bad())?;
        if self.generated_at > chrono::Utc::now().timestamp_millis() + 300_000 {
            return Err("Время снимка из будущего. Проверьте дату на телефоне и компьютере".into());
        }
        if self.version != 1
            || !valid_installation_id(&self.installation_id)
            || !matches!(self.source.platform.as_str(), "ios" | "android")
            || !valid_text(&self.source.app_id, 180)
            || !valid_text(&self.source.name, 180)
            || !valid_text(&self.source.time_zone, 80)
            || !matches!(
                self.source.transport.as_str(),
                "Plugbay Companion" | "FMC Companion"
            )
            || !time(self.generated_at)
            || !time(self.period.start)
            || !time(self.period.end)
            || self.period.start >= self.period.end
            || self.period.end - self.period.start > 9 * 86_400_000
            || self.period.end > self.generated_at + 60_000
            || self.days.len() > 9
            || self.heart_rate.len() > 20_000
            || self.sleep_stages.len() > 10_000
        {
            return Err(bad());
        }
        let inside = |t| self.period.start <= t && t <= self.period.end;
        let mut dates = BTreeSet::new();
        let mut day_totals = Vec::new();
        for day in &self.days {
            let date = NaiveDate::parse_from_str(&day.date, "%Y-%m-%d").map_err(|_| bad())?;
            let measured = chrono::DateTime::from_timestamp_millis(day.measured_at)
                .ok_or_else(bad)?
                .with_timezone(&zone)
                .date_naive();
            if date.to_string() != day.date
                || !dates.insert(&day.date)
                || !inside(day.measured_at)
                || date != measured
                || day.steps > 1_000_000
            {
                return Err(bad());
            }
            day_totals.push(DailyTotal {
                date: day.date.clone(),
                steps: day.steps,
                measured_at: day.measured_at,
            });
        }
        let mut heart = BTreeMap::new();
        for reading in &self.heart_rate {
            if !inside(reading.timestamp) || !(1..=254).contains(&reading.value) {
                return Err(bad());
            }
            heart.insert(reading.timestamp, reading.value);
        }
        let mut stages = BTreeMap::new();
        for stage in &self.sleep_stages {
            if !time(stage.start)
                || !time(stage.end)
                || stage.start >= stage.end
                || stage.end - stage.start > 129_600_000
                || !(1..=4).contains(&stage.kind)
                || stage.end <= self.period.start
                || stage.start >= self.period.end
            {
                return Err(bad());
            }
            stages.insert(
                (stage.start, stage.end, stage.kind),
                Stage {
                    interval: Interval {
                        start: stage.start,
                        end: stage.end,
                    },
                    kind: stage.kind,
                },
            );
        }
        let sleep_stages: Vec<_> = stages.into_values().collect();
        let sessions = sleep_sessions(&sleep_stages);
        let history = DeviceHistory {
            id: format!(
                "companion:{}:{}",
                self.installation_id.to_ascii_lowercase(),
                self.source.app_id
            ),
            name: self.source.name.clone(),
            imported_at: chrono::Utc::now().timestamp_millis(),
            steps: vec![],
            day_totals,
            heart_rate: heart
                .into_iter()
                .map(|(timestamp, value)| Reading { timestamp, value })
                .collect(),
            battery: vec![],
            sleep_stages,
            sleep_sessions: sessions,
            skipped: 0,
            source: Some(format!(
                "{} · {} · {}",
                self.source.transport, self.source.platform, self.source.time_zone
            )),
            generated_at: Some(self.generated_at),
            time_zone: Some(self.source.time_zone.clone()),
        };
        if history.records() == 0 {
            return Err(
                "Нет доступных измерений. Проверьте выбранный источник и разрешения на телефоне"
                    .into(),
            );
        }
        Ok(history)
    }
}

/// A validated v1 snapshot. Identity can be checked before any archive I/O;
/// saving consumes exactly the measurements that passed validation.
pub struct PreparedCompanion {
    installation_id: String,
    period: Period,
    history: DeviceHistory,
}
impl PreparedCompanion {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let (snapshot, history) = CompanionSnapshot::validated(data)?;
        Ok(Self {
            installation_id: snapshot.installation_id,
            period: snapshot.period,
            history,
        })
    }
    pub fn installation_id(&self) -> &str {
        &self.installation_id
    }
    pub fn save(self, archive: &Path) -> Result<Dashboard> {
        storage::save(
            vec![self.history],
            archive,
            Some((self.period.start, self.period.end)),
        )
    }
}

pub fn inspect_companion(data: &[u8]) -> Result<Dashboard> {
    let snapshot = PreparedCompanion::parse(data)?;
    Ok(Dashboard {
        experimental: true,
        watches: vec![snapshot.history.summary()],
    })
}

pub fn import_companion(data: &[u8], archive: &Path) -> Result<Dashboard> {
    PreparedCompanion::parse(data)?.save(archive)
}

// Input is sorted by (start, end, kind); an awake stage never starts a session.
fn sleep_sessions(sleep_stages: &[Stage]) -> Vec<Interval> {
    let mut sessions: Vec<Interval> = Vec::new();
    for stage in sleep_stages.iter().filter(|s| s.kind != 4) {
        if let Some(last) = sessions.last_mut()
            && stage.interval.start <= last.end.saturating_add(5_400_000)
            && stage.interval.end <= last.start.saturating_add(129_600_000)
        {
            last.end = last.end.max(stage.interval.end);
        } else {
            sessions.push(stage.interval);
        }
    }
    sessions
}

pub(crate) fn merge(
    new: &mut DeviceHistory,
    old: DeviceHistory,
    start: i64,
    end: i64,
) -> Result<()> {
    if old.generated_at > new.generated_at {
        return Err("На компьютере уже сохранён более новый снимок этого источника".into());
    }
    let mut days: BTreeMap<_, _> = old
        .day_totals
        .into_iter()
        .map(|d| (d.date.clone(), d))
        .collect();
    for day in new.day_totals.drain(..) {
        days.insert(day.date.clone(), day);
    }
    new.day_totals = days.into_values().collect();
    let replace_heart = !new.heart_rate.is_empty();
    new.heart_rate.extend(
        old.heart_rate
            .into_iter()
            .filter(|r| !replace_heart || r.timestamp < start || r.timestamp > end),
    );
    new.heart_rate.sort_by_key(|r| r.timestamp);
    if new.sleep_stages.is_empty() {
        new.sleep_stages = old.sleep_stages;
        new.sleep_sessions = old.sleep_sessions;
    } else {
        // A phone replaces [start, end), not the parts of an older night outside it.
        // A stage in the new export may itself straddle either boundary.
        let mut stages: BTreeSet<_> = new
            .sleep_stages
            .iter()
            .map(|s| (s.interval.start, s.interval.end, s.kind))
            .collect();
        for Stage {
            interval: span,
            kind,
        } in old.sleep_stages
        {
            if stages.contains(&(span.start, span.end, kind)) {
                continue;
            }
            if span.start < start {
                stages.insert((span.start, span.end.min(start), kind));
            }
            if span.end > end {
                stages.insert((span.start.max(end), span.end, kind));
            }
        }
        new.sleep_stages = stages
            .into_iter()
            .map(|(start, end, kind)| Stage {
                interval: Interval { start, end },
                kind,
            })
            .collect();
        new.sleep_sessions = sleep_sessions(&new.sleep_stages);
    }
    if new.records() > crate::gadgetbridge::MAX_RECORDS {
        return Err("В истории источника больше 500 000 измерений".into());
    }
    Ok(())
}
