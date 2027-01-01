//! Removes a forgotten job's traces from log files under the data folder.
//! Only `<data_dir>/logs/nmhost.log` is checked: the desktop log and the
//! engine's stderr carry no job traces by construction, and plugin logs
//! are held in memory. A trace is the job's id, its input as written
//! without any login, or its name. A failed check is dropped, so a forget
//! still succeeds when the file cannot be read or rewritten.

use std::path::{Path, PathBuf};

use bw_core::ids::JobId;
use bw_core::ports::JobRecord;

pub(crate) fn trace_of(job: &JobRecord) -> Trace {
    Trace {
        id: job.id,
        texts: vec![job.source.input.to_string(), job.source.name.clone()],
    }
}

#[derive(Debug)]
pub(crate) struct Trace {
    pub id: JobId,
    pub texts: Vec<String>,
}

pub(crate) fn scrub(data_dir: Option<&Path>, traces: &[Trace]) {
    let Some(data_dir) = data_dir else { return };
    let path = data_dir.join("logs").join("nmhost.log");
    for _ in 0..3 {
        let Ok(contents) = std::fs::read_to_string(&path) else {
            return;
        };
        let kept: Vec<&str> = contents
            .lines()
            .filter(|line| !traces.iter().any(|trace| is_trace(line, trace)))
            .collect();
        if kept.len() == contents.lines().count() {
            return;
        }
        let temp = temp_path(&path);
        let write = (|| -> std::io::Result<()> {
            std::fs::write(&temp, kept.join("\n").trim_end_matches('\n'))?;
            #[cfg(unix)]
            std::fs::set_permissions(&temp, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
            std::fs::rename(&temp, &path)
        })();
        if write.is_err() {
            let _ = std::fs::remove_file(&temp);
            return;
        }
        if std::fs::read_to_string(&path).is_ok_and(|now| now == contents) {
            return;
        }
    }
}

fn is_trace(line: &str, trace: &Trace) -> bool {
    if line.contains(&format!("added the job {}", trace.id)) {
        return true;
    }
    trace
        .texts
        .iter()
        .any(|text| text.len() >= 3 && line.contains(text.as_str()))
}

fn temp_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_default();
    name.push(".tmp");
    name.push(std::process::id().to_string().as_str());
    path.with_file_name(name)
}
