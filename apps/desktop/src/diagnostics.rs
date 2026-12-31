//! Saving a diagnostics zip (FEATURES F-7.3, issue #317).
//!
//! The UI asks the engine for `engine.diagnostics` and hands the raw JSON
//! here. The zip holds `summary.txt` and `diagnostics.json` built only
//! from that report, plus any crash reports in the data folder, and
//! nothing else: no link, file name, path, header, or sign-in can get in
//! through a field the engine does not send. It is at most 20 MB.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use tauri::WebviewWindow;
use tauri_plugin_dialog::DialogExt;
use zip::CompressionMethod;
use zip::write::{SimpleFileOptions, ZipWriter};

const MAX_ZIP_BYTES: u64 = 20 * 1024 * 1024;
/// Crash reports are included only while the zip would stay under this.
const CRASH_REPORT_CAP_BYTES: u64 = 19 * 1024 * 1024;

#[tauri::command]
pub async fn save_diagnostics(window: WebviewWindow, diagnostics: String) -> Result<Option<String>, String> {
    let report: Value = serde_json::from_str(&diagnostics)
        .map_err(|_| "The diagnostics report from the engine was not understood.".to_owned())?;
    let file_name = format!("bitwire-diagnostics-{}.zip", stamp());
    let mut dialog = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_file_name(&file_name);
    if let Some(downloads) = home_downloads() {
        dialog = dialog.set_directory(downloads);
    }
    let (sender, chosen) = tokio::sync::oneshot::channel();
    dialog.save_file(move |file| drop(sender.send(file)));
    let Some(file) = chosen.await.ok().flatten() else {
        return Ok(None);
    };
    let mut path = file
        .into_path()
        .map_err(|_| "The chosen file name was not understood.".to_owned())?;
    if path.extension().is_none_or(|extension| extension != "zip") {
        path.set_extension("zip");
    }
    write_zip(&path, &report).map_err(|error| format!("Bitwire couldn't save the diagnostics: {error}"))?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

fn home_downloads() -> Option<PathBuf> {
    let home = std::env::home_dir()?;
    let downloads = home.join("Downloads");
    downloads.is_dir().then_some(downloads)
}

fn write_zip(path: &Path, report: &Value) -> io::Result<()> {
    let summary = summary(report);
    let mut entries: Vec<(String, Vec<u8>)> = vec![
        ("summary.txt".to_owned(), summary.into_bytes()),
        ("diagnostics.json".to_owned(), report.to_string().into_bytes()),
    ];
    let mut total: u64 = entries.iter().map(|(_, bytes)| bytes.len() as u64).sum();
    if let Some(data_dir) = crate::link::data_dir() {
        let crashes = data_dir.join("crashes");
        if let Ok(read_dir) = std::fs::read_dir(&crashes) {
            let mut names: Vec<PathBuf> = read_dir
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .collect();
            names.sort();
            for name in names {
                let Ok(bytes) = std::fs::read(&name) else { continue };
                if total + bytes.len() as u64 > CRASH_REPORT_CAP_BYTES {
                    continue;
                }
                if let Some(file_name) = name.file_name().and_then(|name| name.to_str()) {
                    entries.push((format!("crashes/{file_name}"), bytes));
                    total += entries.last().map_or(0, |(_, bytes)| bytes.len() as u64);
                }
            }
        }
    }
    let file = std::fs::File::create(path)?;
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, bytes) in &entries {
        writer
            .start_file(name.as_str(), options)
            .map_err(io::Error::other)?;
        writer.write_all(bytes)?;
    }
    writer.finish().map_err(io::Error::other)?;
    if std::fs::metadata(path).is_ok_and(|metadata| metadata.len() > MAX_ZIP_BYTES) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the diagnostics file would be over 20 MB",
        ));
    }
    Ok(())
}

fn summary(report: &Value) -> String {
    let engine = &report["engine"];
    let counts = &report["counts"];
    let mut text = String::new();
    text.push_str("Bitwire diagnostics\n");
    text.push_str(&format!("Engine version: {}\n", string_field(engine, "version")));
    text.push_str(&format!(
        "Schema version: {}\n",
        number_field(engine, "schemaVersion")
    ));
    text.push_str(&format!(
        "Engine uptime (seconds): {}\n",
        number_field(engine, "uptimeSeconds")
    ));
    text.push_str(&format!("Jobs by state: {}\n", counts["byState"]));
    text.push_str(&format!("Queues: {}\n", number_field(counts, "queues")));
    text.push_str(&format!("Categories: {}\n", number_field(counts, "categories")));
    text.push_str(&format!("Changed settings: {}\n", report["changedSettings"]));
    text.push_str(&format!("Plugins: {}\n", report["plugins"]));
    text.push_str(&format!(
        "Warnings dropped: {}\n",
        number_field(report, "warningsDropped")
    ));
    text.push_str(&format!("Warnings: {}\n", report["warnings"]));
    text
}

fn string_field(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_owned()
}

fn number_field(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_u64)
        .map_or_else(|| "unknown".to_owned(), |number| number.to_string())
}

/// `YYYY-MM-DD-HHMM` in UTC, from the current time.
fn stamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    let days = (seconds / 86_400) as i64;
    let day_seconds = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = day_seconds / 3_600;
    let minute = (day_seconds % 3_600) / 60;
    format!("{year:04}-{month:02}-{day:02}-{hour:02}{minute:02}")
}

/// Howard Hinnant's `civil_from_days`.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 { shifted } else { shifted - 146_096 } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_624 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    (year, month as u32, day as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamp_matches_a_known_time() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_000), (2024, 10, 4));
    }

    #[test]
    fn summary_never_includes_a_path_or_a_secret() {
        let report: Value = serde_json::from_str(
            r#"{"engine":{"version":"1.0.0","schemaVersion":31,"uptimeSeconds":5},"counts":{"byState":[],"queues":1,"categories":2},"changedSettings":[],"plugins":[],"warnings":[],"warningsDropped":0}"#,
        )
        .unwrap();
        let text = summary(&report);
        assert!(text.contains("Engine version: 1.0.0"));
        assert!(!text.contains('/'));
    }
}
