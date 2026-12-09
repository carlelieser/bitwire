//! `cargo xtask bench`: collects `BENCH {json}` lines from the benches,
//! records baselines per machine, and gates regressions (ARCHITECTURE §14).

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

/// The regression gate: a metric more than 5% worse than its baseline fails.
pub const TOLERANCE: f64 = 0.05;

/// One measured metric; lower is better.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Metric {
    pub value: f64,
    pub unit: String,
}

/// Metrics by name, ordered so baseline files diff cleanly.
pub type Results = BTreeMap<String, Metric>;

#[derive(Deserialize)]
struct Line {
    name: String,
    value: f64,
    unit: String,
}

/// Collects every `BENCH {json}` line from bench output; other lines are ignored.
pub fn parse(output: &str) -> Result<Results, String> {
    let mut results = Results::new();
    for line in output.lines().filter_map(|line| line.strip_prefix("BENCH ")) {
        let parsed: Line =
            serde_json::from_str(line).map_err(|error| format!("bad bench line {line:?}: {error}"))?;
        let metric = Metric {
            value: parsed.value,
            unit: parsed.unit,
        };
        if results.insert(parsed.name.clone(), metric).is_some() {
            return Err(format!("bench {} reported twice", parsed.name));
        }
    }
    Ok(results)
}

/// How one metric compares with its baseline.
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Within {
        change: f64,
    },
    Regressed {
        change: f64,
    },
    /// In the baseline but not measured now.
    Missing,
    /// Measured now but not in the baseline; record a new baseline.
    New,
    UnitChanged,
}

impl fmt::Display for Verdict {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Within { change } => write!(formatter, "ok ({:+.1}%)", change * 100.0),
            Self::Regressed { change } => write!(formatter, "REGRESSED ({:+.1}%)", change * 100.0),
            Self::Missing => formatter.write_str("MISSING"),
            Self::New => formatter.write_str("new (no baseline)"),
            Self::UnitChanged => formatter.write_str("UNIT CHANGED"),
        }
    }
}

impl Verdict {
    pub fn fails(&self) -> bool {
        matches!(self, Self::Regressed { .. } | Self::Missing | Self::UnitChanged)
    }
}

/// Every metric in either set, with its verdict.
pub fn compare(baseline: &Results, current: &Results) -> Vec<(String, Verdict)> {
    let names: std::collections::BTreeSet<&String> = baseline.keys().chain(current.keys()).collect();
    names
        .into_iter()
        .map(|name| (name.clone(), verdict(baseline.get(name), current.get(name))))
        .collect()
}

fn verdict(baseline: Option<&Metric>, current: Option<&Metric>) -> Verdict {
    let (baseline, current) = match (baseline, current) {
        (Some(baseline), Some(current)) => (baseline, current),
        (Some(_), None) => return Verdict::Missing,
        _ => return Verdict::New,
    };
    if baseline.unit != current.unit {
        return Verdict::UnitChanged;
    }
    let change = if baseline.value > 0.0 {
        current.value / baseline.value - 1.0
    } else {
        0.0
    };
    if change > TOLERANCE {
        Verdict::Regressed { change }
    } else {
        Verdict::Within { change }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn results(entries: &[(&str, f64)]) -> Results {
        entries
            .iter()
            .map(|(name, value)| {
                (
                    (*name).to_owned(),
                    Metric {
                        value: *value,
                        unit: "ms".into(),
                    },
                )
            })
            .collect()
    }

    #[test]
    fn parse_keeps_only_bench_lines() {
        let output = "Compiling\nBENCH {\"name\":\"a\",\"value\":1.5,\"unit\":\"ms\"}\nnoise BENCH x\n";

        assert_eq!(parse(output), Ok(results(&[("a", 1.5)])));
    }

    #[test]
    fn parse_rejects_duplicates_and_bad_json() {
        let line = "BENCH {\"name\":\"a\",\"value\":1,\"unit\":\"ms\"}\n";

        assert!(parse(&line.repeat(2)).is_err());
        assert!(parse("BENCH {oops").is_err());
    }

    #[test]
    fn more_than_five_percent_slower_regresses() {
        let baseline = results(&[("fast", 100.0), ("slow", 100.0), ("gone", 1.0)]);
        let current = results(&[("fast", 104.9), ("slow", 105.1), ("fresh", 1.0)]);

        let verdicts: BTreeMap<String, Verdict> = compare(&baseline, &current).into_iter().collect();

        assert!(!verdicts["fast"].fails());
        assert!(verdicts["slow"].fails());
        assert_eq!(verdicts["gone"], Verdict::Missing);
        assert_eq!(verdicts["fresh"], Verdict::New);
        assert!(!verdicts["fresh"].fails());
    }

    #[test]
    fn a_unit_change_fails_the_gate() {
        let baseline = results(&[("a", 1.0)]);
        let mut current = baseline.clone();
        current.get_mut("a").unwrap().unit = "ns/op".into();

        assert_eq!(compare(&baseline, &current)[0].1, Verdict::UnitChanged);
    }
}
