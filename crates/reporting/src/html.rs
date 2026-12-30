use crate::{Distribution, Image, Report};
use serde::Serialize;
use serde_json::Value;
use std::io::{self, Write};

const HEAD: &str = r#"<!doctype html>
<html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
<title>Resut Benchmark report</title>
<style>
:root { color-scheme: light dark; font: 16px/1.5 system-ui, sans-serif }
body { margin: 2rem auto; padding: 0 1rem; max-width: 90rem }
h1, h2, h3 { line-height: 1.2 }
.scroll { overflow-x: auto }
table { border-collapse: collapse; width: 100%; text-align: left }
th, td { padding: .5rem; border-bottom: 1px solid GrayText; vertical-align: top }
article { padding-block: .75rem; border-bottom: 1px solid GrayText }
summary { cursor: pointer }
pre { white-space: pre-wrap; overflow-wrap: anywhere }
img { width: 100%; max-width: 18rem; height: auto }
</style>
<body><main>
"#;

pub fn write_html(
    mut out: impl Write,
    report: &Report,
    mut image_bytes: impl FnMut(&Image) -> io::Result<Vec<u8>>,
) -> io::Result<()> {
    out.write_all(HEAD.as_bytes())?;
    write!(out, "<h1>Resut Benchmark report</h1><p>Run <code>")?;
    value(&mut out, &report.run["run_id"])?;
    write!(out, "</code> · ")?;
    value(&mut out, &report.run["status"])?;
    write!(out, "</p><h2>Comparability</h2><ul>")?;
    for label in &report.comparability {
        write!(out, "<li>")?;
        escape(&mut out, label)?;
        write!(out, "</li>")?;
    }
    write!(out, "</ul><h2>Build identities</h2>")?;
    for identity in &report.identities {
        write!(out, "<details open><summary>")?;
        escape(&mut out, &identity.instance_id)?;
        for label in &identity.labels {
            write!(out, " · ")?;
            escape(&mut out, label)?;
        }
        write!(out, "</summary>")?;
        pretty(&mut out, &identity.recorded)?;
        write!(out, "</details>")?;
    }
    details(&mut out, "Workload", &report.workload)?;
    write!(out, "<h2>Trial and block counts</h2>")?;
    pretty(&mut out, &report.counts)?;
    if let Some(rows) = &report.other_cpu {
        write!(
            out,
            "<h2>Other CPU load</h2><table><thead><tr><th>Instance</th><th>Phase</th><th>Excluded above limit</th><th>Excluded for unavailable reading</th><th>Highest measured (% of one logical CPU)</th></tr></thead><tbody>"
        )?;
        for row in rows {
            write!(out, "<tr><td>")?;
            escape(&mut out, &row.instance_id)?;
            write!(out, "</td><td>")?;
            serialized_value(&mut out, row.phase)?;
            write!(
                out,
                "</td><td>{}</td><td>{}</td><td>",
                row.above_limit, row.unavailable
            )?;
            if let Some(value) = row.highest_measured_percent {
                write!(out, "{value:.2}")?;
            } else {
                write!(out, "Unavailable")?;
            }
            write!(out, "</td></tr>")?;
        }
        write!(out, "</tbody></table>")?;
    }
    write!(
        out,
        "<h2>Measurement summaries</h2><p>Measured samples only. IQR starts at 4 samples. p95 starts at {} samples. Percentiles use linear interpolation.</p>",
        Distribution::P95_MIN_SAMPLES
    )?;
    write!(
        out,
        "<div class=\"scroll\"><table><thead><tr><th>Case</th><th>Instance</th><th>Phase</th><th>Metric</th><th>Measurement</th><th>n / eligible</th><th>Excluded</th><th>Missing</th><th>Median</th><th>Min–max</th><th>IQR</th><th>p95</th></tr></thead><tbody>"
    )?;
    for row in &report.summaries {
        write!(out, "<tr><td>")?;
        case_label(&mut out, &row.case)?;
        write!(out, "</td><td>")?;
        escape(&mut out, &row.instance_id)?;
        write!(out, "</td><td>")?;
        serialized_value(&mut out, row.phase)?;
        write!(out, "</td><td>")?;
        serialized_value(&mut out, row.metric)?;
        write!(out, "</td><td>")?;
        if let Some(measurement) = &row.measurement {
            details(&mut out, "Definition", measurement)?;
        } else {
            write!(out, "Unavailable")?;
        }
        write!(
            out,
            "</td><td>{} / {}</td><td>{}</td><td>",
            row.distribution.n, row.eligible, row.excluded
        )?;
        for (reason, count) in &row.missing {
            write!(out, "{count} × ")?;
            escape(&mut out, reason)?;
            write!(out, "<br>")?;
        }
        write!(out, "</td><td>")?;
        number(&mut out, row.distribution.median)?;
        write!(out, "</td><td>")?;
        if let (Some(min), Some(max)) = (row.distribution.min, row.distribution.max) {
            write!(out, "{min}–{max}")?;
        } else {
            write!(out, "—")?;
        }
        write!(out, "</td><td>")?;
        number(&mut out, row.distribution.iqr)?;
        write!(out, "</td><td>")?;
        number(&mut out, row.distribution.p95)?;
        write!(out, "</td></tr>")?;
    }
    write!(out, "</tbody></table></div>")?;
    if let Some(context) = report.g2_comparison_context {
        write!(out, "<h2>G2 Klein observations</h2><p>")?;
        escape(&mut out, context)?;
        write!(
            out,
            "</p><div class=\"scroll\"><table><thead><tr><th>Instance</th><th>Metric</th><th>Unit</th><th>G2 median (min–max), n=5</th><th>Run median (min–max)</th><th>Run n</th><th>Median delta</th></tr></thead><tbody>"
        )?;
        for row in &report.g2_comparison {
            write!(out, "<tr><td>")?;
            escape(&mut out, &row.instance_id)?;
            write!(out, "</td><td>")?;
            serialized_value(&mut out, row.metric)?;
            write!(
                out,
                "</td><td>{}</td><td>{:.3} ({:.3}–{:.3})</td><td>",
                row.unit, row.g2.median, row.g2.min, row.g2.max
            )?;
            if let Some(run) = &row.observed {
                write!(out, "{:.3} ({:.3}–{:.3})", run.median, run.min, run.max)?;
            } else {
                write!(out, "Unavailable")?;
            }
            write!(out, "</td><td>{}</td><td>", row.measured_samples)?;
            if let Some(delta) = row.median_delta_percent {
                write!(out, "{delta:+.2}%")?;
            }
            write!(out, "</td></tr>")?;
        }
        write!(out, "</tbody></table></div>")?;
    }
    write!(out, "<h2>Aligned trials and images</h2>")?;
    for case in &report.cases {
        write!(out, "<h3>")?;
        case_label(&mut out, &case.case)?;
        write!(out, "</h3><div class=\"scroll\"><table><thead><tr>")?;
        for instance in case.instances.keys() {
            write!(out, "<th scope=\"col\">")?;
            escape(&mut out, instance)?;
            write!(out, "</th>")?;
        }
        write!(out, "</tr></thead><tbody><tr>")?;
        for trials in case.instances.values() {
            write!(out, "<td>")?;
            if trials.is_empty() {
                write!(out, "<p>No recorded trials for this instance and case.</p>")?;
            }
            for trial in trials {
                write!(out, "<article><strong>Trial {} · ", trial.trial_id)?;
                serialized_value(&mut out, trial.phase)?;
                write!(out, " · ")?;
                value(&mut out, &trial.status)?;
                write!(out, "</strong>")?;
                for reason in &trial.exclusions {
                    write!(out, "<br>Excluded · ")?;
                    escape(&mut out, reason)?;
                }
                if let Some(image) = &trial.image {
                    let bytes = image_bytes(image)?;
                    write!(
                        out,
                        "<p><img loading=\"lazy\" alt=\"Generated image from trial {}\" src=\"data:image/png;base64,",
                        trial.trial_id
                    )?;
                    out.write_all(base64::encode(bytes).as_bytes())?;
                    write!(out, "\"></p>")?;
                } else if let Some(reason) = trial.image_missing_reason {
                    write!(out, "<p>Image unavailable · ")?;
                    escape(&mut out, reason)?;
                    write!(out, "</p>")?;
                }
                if let Some(reason) = trial.settings_missing_reason {
                    write!(out, "<p>Effective settings unavailable · ")?;
                    escape(&mut out, reason)?;
                    write!(out, "</p>")?;
                } else {
                    details(&mut out, "Effective settings", &trial.effective_settings)?;
                }
                write!(out, "</article>")?;
            }
            write!(out, "</td>")?;
        }
        write!(out, "</tr></tbody></table></div>")?;
    }
    write!(out, "<h2>Schedule and host state</h2>")?;
    for (heading, field) in [
        ("Schedule order", "schedule"),
        ("Environment identity", "environment"),
        ("Host policy", "host_policy"),
        ("Host baseline", "host_baseline"),
        ("Block attempts and host checks", "block_results"),
        ("Run failure", "failure"),
    ] {
        details(&mut out, heading, &report.run[field])?;
    }
    details(
        &mut out,
        "Threshold commitment",
        &report.threshold_commitment,
    )?;
    write!(out, "<h2>Raw trials</h2>")?;
    details(
        &mut out,
        "Trial evidence and provenance",
        &report.run["trials"],
    )?;
    write!(out, "</main></body></html>")
}

fn case_label(out: &mut impl Write, case: &crate::Case) -> io::Result<()> {
    if let (Some(prompt), Some(seed)) = (&case.prompt, case.seed) {
        escape(out, prompt)?;
        write!(out, " · seed {seed}")
    } else {
        write!(out, "Process startup")
    }
}

fn number(out: &mut impl Write, value: Option<f64>) -> io::Result<()> {
    match value {
        Some(value) => write!(out, "{value}"),
        None => write!(out, "—"),
    }
}

fn details(out: &mut impl Write, title: &str, data: &impl Serialize) -> io::Result<()> {
    write!(out, "<details><summary>")?;
    escape(out, title)?;
    write!(out, "</summary>")?;
    pretty(out, data)?;
    write!(out, "</details>")
}

fn pretty(out: &mut impl Write, data: &impl Serialize) -> io::Result<()> {
    write!(out, "<pre>")?;
    escape(out, &serde_json::to_string_pretty(data)?)?;
    write!(out, "</pre>")
}

fn serialized_value(out: &mut impl Write, data: impl Serialize) -> io::Result<()> {
    value(out, &serde_json::to_value(data)?)
}

fn value(out: &mut impl Write, value: &Value) -> io::Result<()> {
    escape(out, value.as_str().unwrap_or(&value.to_string()))
}

fn escape(out: &mut impl Write, value: &str) -> io::Result<()> {
    let mut start = 0;
    for (index, ch) in value.char_indices() {
        let replacement = match ch {
            '&' => "&amp;",
            '<' => "&lt;",
            '>' => "&gt;",
            '"' => "&quot;",
            '\'' => "&#39;",
            _ => continue,
        };
        out.write_all(&value.as_bytes()[start..index])?;
        out.write_all(replacement.as_bytes())?;
        start = index + ch.len_utf8();
    }
    out.write_all(&value.as_bytes()[start..])
}
