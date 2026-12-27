//! Optional OBS / Streamer live subtitle output (`yayin/altyazi.txt` + `yayin/altyazi_YYYYMMDD.srt`).
//! Lets OBS Studio "Text (GDI+)" sources read live translated subtitles cleanly from disk while
//! archiving a timestamped `.srt` transcript for VOD editing.

use crate::config::atomic_write_text;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Formats a millisecond duration into standard SubRip timestamp format (`HH:MM:SS,mmm`).
pub fn format_srt_time(ms: u64) -> String {
    let millis = ms % 1000;
    let total_secs = ms / 1000;
    let secs = total_secs % 60;
    let total_mins = total_secs / 60;
    let mins = total_mins % 60;
    let hours = total_mins / 60;
    format!("{hours:02}:{mins:02}:{secs:02},{millis:03}")
}

pub struct StreamOutput {
    base_dir: PathBuf,
    started: Instant,
    cue_index: u32,
    srt_filename: String,
    last_text: String,
}

impl StreamOutput {
    pub fn new(base_dir: &Path) -> Self {
        let stamp = crate::tools::local_backup_stamp();
        let date_part = stamp.split('_').next().unwrap_or("session");
        Self {
            base_dir: base_dir.to_path_buf(),
            started: Instant::now(),
            cue_index: 0,
            srt_filename: format!("altyazi_{date_part}.srt"),
            last_text: String::new(),
        }
    }

    pub fn stream_dir(&self) -> PathBuf {
        self.base_dir.join("yayin")
    }

    /// Writes the active subtitle to `yayin/altyazi.txt` and appends a cue to `yayin/altyazi_YYYYMMDD.srt`.
    pub fn on_show(&mut self, text: &str, hold_ms: u64) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        let dir = self.stream_dir();
        let _ = fs::create_dir_all(&dir);
        let _ = atomic_write_text(&dir.join("altyazi.txt"), trimmed);

        if trimmed == self.last_text {
            return;
        }
        self.last_text = trimmed.to_string();
        self.cue_index = self.cue_index.saturating_add(1);
        let start_ms = self.started.elapsed().as_millis() as u64;
        let end_ms = start_ms.saturating_add(hold_ms.clamp(1500, 12_000));
        let start_s = format_srt_time(start_ms);
        let end_s = format_srt_time(end_ms);
        let srt_path = dir.join(&self.srt_filename);
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&srt_path) {
            let _ = writeln!(f, "{}\n{start_s} --> {end_s}\n{trimmed}\n", self.cue_index);
        }
    }

    /// Clears `yayin/altyazi.txt` so the OBS overlay hides cleanly when subtitles expire.
    pub fn on_hide(&mut self) {
        if self.last_text.is_empty() {
            return;
        }
        self.last_text.clear();
        let dir = self.stream_dir();
        let _ = fs::create_dir_all(&dir);
        let _ = atomic_write_text(&dir.join("altyazi.txt"), "");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_srt_time_produces_valid_subrip_timestamps() {
        assert_eq!(format_srt_time(0), "00:00:00,000");
        assert_eq!(format_srt_time(1234), "00:00:01,234");
        assert_eq!(format_srt_time(65_432), "00:01:05,432");
        assert_eq!(format_srt_time(3_661_007), "01:01:01,007");
    }

    #[test]
    fn stream_output_writes_txt_and_srt_and_clears_on_hide() {
        let dir = std::env::temp_dir().join(format!("gta5_tr_stream_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut so = StreamOutput::new(&dir);
        so.on_show("Polislerden kurtul.", 3500);
        assert_eq!(
            fs::read_to_string(dir.join("yayin").join("altyazi.txt")).unwrap(),
            "Polislerden kurtul."
        );
        let srt_path = dir.join("yayin").join(&so.srt_filename);
        let srt = fs::read_to_string(&srt_path).unwrap();
        assert!(srt.contains("1\n"));
        assert!(srt.contains(" --> "));
        assert!(srt.contains("Polislerden kurtul."));
        so.on_hide();
        assert_eq!(
            fs::read_to_string(dir.join("yayin").join("altyazi.txt")).unwrap(),
            ""
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
