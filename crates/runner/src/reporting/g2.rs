use crate::{record::RunRecord, suite::AdapterKind};
use resut_bench_adapters::{KLEIN_MODEL, KLEIN_REVISION};
use resut_bench_reporting::{G2Comparison, Metric, Phase, Range, Summary};
use serde_json::Value;

const PROMPT: &str = "A blue ceramic mug on a wooden table in morning light.";

pub(super) fn comparisons(
    run: &RunRecord,
    workload: &Value,
    summaries: &[Summary],
) -> Vec<G2Comparison> {
    if workload["model"] != KLEIN_MODEL
        || workload["model_revision"] != KLEIN_REVISION
        || workload["width"] != 512
        || workload["height"] != 512
        || workload["steps"] != 4
        || workload["precision"] == "u8"
    {
        return Vec::new();
    }
    summaries
        .iter()
        .filter_map(|s| {
            if s.phase != Phase::PerInvocation
                || s.case.seed != Some(42)
                || s.case.prompt.as_deref() != Some(PROMPT)
            {
                return None;
            }
            let adapter = run
                .providers
                .iter()
                .find(|p| p.instance_id == s.instance_id)?
                .adapter;
            // Median, minimum and maximum from G2's five measured trials per provider.
            let (g2, unit, divisor) = match (adapter, s.metric) {
                (AdapterKind::Mflux, Metric::WallTime) => {
                    ([5.293657125, 5.040805167, 5.364946042], "s", 1e9)
                }
                (AdapterKind::Diffusers, Metric::WallTime) => {
                    ([16.650700041, 15.987785083, 20.156057], "s", 1e9)
                }
                (AdapterKind::Mflux, Metric::ProcessRss) => (
                    [9.008514404296875, 9.007583618164062, 9.0760498046875],
                    "GiB",
                    1073741824.0,
                ),
                (AdapterKind::Diffusers, Metric::ProcessRss) => (
                    [0.676605224609375, 0.65008544921875, 0.6875762939453125],
                    "GiB",
                    1073741824.0,
                ),
                (AdapterKind::Mflux, Metric::ProcessPhysicalFootprint) => (
                    [11.110817462205887, 11.10318811237812, 11.145760133862495],
                    "GiB",
                    1073741824.0,
                ),
                (AdapterKind::Diffusers, Metric::ProcessPhysicalFootprint) => (
                    [17.464509755373, 17.460634000599384, 17.46649344265461],
                    "GiB",
                    1073741824.0,
                ),
                _ => return None,
            };
            let [median, min, max] = g2;
            let distribution = &s.distribution;
            let observed = distribution
                .median
                .zip(distribution.min.zip(distribution.max))
                .map(|(median, (min, max))| Range {
                    median: median / divisor,
                    min: min as f64 / divisor,
                    max: max as f64 / divisor,
                });
            Some(G2Comparison {
                instance_id: s.instance_id.clone(),
                metric: s.metric,
                unit,
                g2: Range { median, min, max },
                measured_samples: distribution.n,
                median_delta_percent: observed
                    .as_ref()
                    .filter(|_| s.other_cpu_excluded.is_none() || distribution.n >= 2)
                    .map(|value| 100.0 * (value.median / median - 1.0)),
                observed,
            })
        })
        .collect()
}
