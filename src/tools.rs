use crate::config::atomic_write_text;
use chrono::{DateTime, Duration, Local};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct HistoryEntry {
    pub time: String,
    pub zone: String,
    pub source: String,
    pub target: String,
}

#[derive(Debug, Default)]
pub struct TranslationHistory {
    entries: VecDeque<HistoryEntry>,
}

impl TranslationHistory {
    pub fn push(&mut self, zone: &str, source: &str, target: &str) {
        self.entries.push_front(HistoryEntry {
            time: Local::now().format("%H:%M:%S").to_string(),
            zone: zone.to_string(),
            source: source.split_whitespace().collect::<Vec<_>>().join(" "),
            target: target.replace(['\r', '\n'], " | ").trim().to_string(),
        });
        while self.entries.len() > 30 {
            self.entries.pop_back();
        }
    }

    #[allow(dead_code)]
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn format_text(&self) -> String {
        if self.entries.is_empty() {
            return "Henüz çevrilmiş bir metin yok.\r\nGTA Online oynarken altyazılar, yönergeler, bildirimler ve telefon mesajları burada birikecek.".into();
        }
        let mut out = String::new();
        for e in &self.entries {
            out.push_str(&format!("[{}] [{}]\r\n", e.time, e.zone));
            out.push_str(&format!("Çeviri : {}\r\n", e.target));
            out.push_str(&format!("Kaynak : {}\r\n", e.source));
            out.push_str("------------------------------------------------------------\r\n");
        }
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CooldownEntry {
    pub name: String,
    pub ends_at: String, // RFC3339
}

pub struct CooldownPreset {
    pub key: &'static str,
    pub name: &'static str,
    #[allow(dead_code)]
    pub minutes: i64,
}

pub const COOLDOWN_PRESETS: &[CooldownPreset] = &[
    CooldownPreset {
        key: "CayoSolo",
        name: "Cayo Perico (Solo Bekleme - 144 dk)",
        minutes: 144,
    },
    CooldownPreset {
        key: "CayoTeam",
        name: "Cayo Perico (Ekip Bekleme - 48 dk)",
        minutes: 48,
    },
    CooldownPreset {
        key: "Nightclub",
        name: "Gece Kulübü Kasası (48 dk)",
        minutes: 48,
    },
    CooldownPreset {
        key: "Bunker",
        name: "Bunker Üretim / İkmal (140 dk)",
        minutes: 140,
    },
    CooldownPreset {
        key: "AcidLab",
        name: "Asit Laboratuvarı (180 dk)",
        minutes: 180,
    },
    CooldownPreset {
        key: "Wheel",
        name: "Casino Şans Çarkı (24 saat)",
        minutes: 1440,
    },
];

#[derive(Debug, Default)]
pub struct CooldownManager {
    pub active: BTreeMap<String, (String, DateTime<Local>)>,
}

impl CooldownManager {
    pub fn load(path: &Path) -> Self {
        let mut mgr = Self::default();
        if let Ok(raw) = fs::read_to_string(path) {
            if let Ok(map) = serde_json::from_str::<BTreeMap<String, CooldownEntry>>(&raw) {
                let now = Local::now();
                for (k, v) in map {
                    if let Ok(dt) = DateTime::parse_from_rfc3339(&v.ends_at) {
                        let local_dt = dt.with_timezone(&Local);
                        if local_dt > now {
                            mgr.active.insert(k, (v.name, local_dt));
                        }
                    }
                }
            }
        }
        mgr
    }

    pub fn save(&self, path: &Path) {
        let mut map = BTreeMap::new();
        for (k, (name, dt)) in &self.active {
            map.insert(
                k.clone(),
                CooldownEntry {
                    name: name.clone(),
                    ends_at: dt.to_rfc3339(),
                },
            );
        }
        if let Ok(json) = serde_json::to_string_pretty(&map) {
            let _ = atomic_write_text(path, &json);
        }
    }

    pub fn start(&mut self, key: &str, name: &str, minutes: i64, path: &Path) {
        let ends = Local::now() + Duration::minutes(minutes.clamp(1, 2880));
        self.active
            .insert(key.to_string(), (name.to_string(), ends));
        self.save(path);
    }

    #[allow(dead_code)]
    pub fn stop(&mut self, key: &str, path: &Path) {
        if self.active.remove(key).is_some() {
            self.save(path);
        }
    }

    pub fn remaining_str(&self, key: &str) -> String {
        if let Some((_, ends)) = self.active.get(key) {
            let rem = *ends - Local::now();
            if rem.num_seconds() > 0 {
                let s = rem.num_seconds();
                return format!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60);
            }
            return "DOLDU!".into();
        }
        "Hazır".into()
    }

    pub fn take_expired(&mut self, path: &Path) -> Vec<String> {
        let now = Local::now();
        let expired_keys: Vec<String> = self
            .active
            .iter()
            .filter(|(_, (_, dt))| now >= *dt)
            .map(|(k, _)| k.clone())
            .collect();
        let mut names = Vec::new();
        for k in expired_keys {
            if let Some((name, _)) = self.active.remove(&k) {
                names.push(name);
            }
        }
        if !names.is_empty() {
            self.save(path);
        }
        names
    }
}

#[derive(Debug, Clone)]
pub struct HeistInput {
    pub base_loot: f64,
    pub secondary_loot: f64,
    pub hard_mode: bool,
    pub fee_percent: f64,
    pub cuts: [u32; 4],
}

#[derive(Debug, Clone)]
pub struct HeistResult {
    pub gross: i64,
    pub fee_amount: i64,
    pub net: i64,
    pub total_cut_pct: u32,
    pub player_payouts: [i64; 4],
}

pub fn calculate_heist(input: &HeistInput) -> HeistResult {
    let base = if input.hard_mode {
        input.base_loot.max(0.0) * 1.10
    } else {
        input.base_loot.max(0.0)
    };
    let sec = input.secondary_loot.max(0.0);
    let fee = input.fee_percent.clamp(0.0, 100.0);
    let gross = base + sec;
    let net = (gross * (1.0 - fee / 100.0)).max(0.0);
    let fee_amount = (gross - net).max(0.0);
    let total_cut_pct: u32 = input.cuts.iter().sum();
    let mut payouts = [0i64; 4];
    for i in 0..4 {
        payouts[i] = (net * (input.cuts[i] as f64) / 100.0).round() as i64;
    }
    HeistResult {
        gross: gross.round() as i64,
        fee_amount: fee_amount.round() as i64,
        net: net.round() as i64,
        total_cut_pct,
        player_payouts: payouts,
    }
}

pub fn format_dollars(v: i64) -> String {
    let neg = v < 0;
    let digits = v.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    let formatted: String = out.chars().rev().collect();
    if neg {
        format!("-${formatted}")
    } else {
        format!("${formatted}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heist_calculator_hard_mode_and_cuts() {
        let res = calculate_heist(&HeistInput {
            base_loot: 1_300_000.0,
            secondary_loot: 450_000.0,
            hard_mode: true,
            fee_percent: 12.0,
            cuts: [85, 15, 0, 0],
        });
        assert_eq!(res.gross, 1_880_000);
        assert_eq!(res.net, 1_654_400);
        assert_eq!(res.total_cut_pct, 100);
        assert_eq!(res.player_payouts[0], 1_406_240);
        assert_eq!(format_dollars(1_406_240), "$1.406.240");
    }

    #[test]
    fn heist_clamps_invalid_fee() {
        let res = calculate_heist(&HeistInput {
            base_loot: 1_000_000.0,
            secondary_loot: 0.0,
            hard_mode: false,
            fee_percent: 250.0,
            cuts: [100, 0, 0, 0],
        });
        assert_eq!(res.net, 0);
        assert_eq!(res.player_payouts[0], 0);
    }
}
