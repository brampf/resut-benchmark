use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Distribution {
    pub n: usize,
    pub median: Option<f64>,
    pub min: Option<u64>,
    pub max: Option<u64>,
    pub iqr: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub p95: Option<f64>,
}

impl Distribution {
    /// At least five expected observations in the top 5% before reporting a tail.
    pub const P95_MIN_SAMPLES: usize = 100;

    pub fn of(values: &[u64]) -> Self {
        let mut sorted = values.to_vec();
        sorted.sort_unstable();
        let n = sorted.len();
        Self {
            n,
            median: (n > 0).then(|| percentile(&sorted, 0.5)),
            min: sorted.first().copied(),
            max: sorted.last().copied(),
            iqr: (n >= 4).then(|| percentile(&sorted, 0.75) - percentile(&sorted, 0.25)),
            p95: (n >= Self::P95_MIN_SAMPLES).then(|| percentile(&sorted, 0.95)),
        }
    }
}

fn percentile<T: Copy + IntoSample>(sorted: &[T], p: f64) -> f64 {
    let index = p * (sorted.len() - 1) as f64;
    let lo = sorted[index.floor() as usize].into_sample();
    let hi = sorted[index.ceil() as usize].into_sample();
    lo + (hi - lo) * index.fract()
}

trait IntoSample {
    fn into_sample(self) -> f64;
}
impl IntoSample for u64 {
    fn into_sample(self) -> f64 {
        self as f64
    }
}
impl IntoSample for f64 {
    fn into_sample(self) -> f64 {
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    WithinBudget,
    Improved,
    Regressed,
    Inconclusive,
}

impl Verdict {
    pub fn exit_code(self) -> u8 {
        match self {
            Self::WithinBudget => 0,
            Self::Improved => 8,
            Self::Regressed => 9,
            Self::Inconclusive => 10,
        }
    }

    pub fn combine(self, other: Self) -> Self {
        if self == Self::Regressed || other == Self::Regressed {
            Self::Regressed
        } else if self == Self::Inconclusive || other == Self::Inconclusive {
            Self::Inconclusive
        } else if self == Self::Improved || other == Self::Improved {
            Self::Improved
        } else {
            Self::WithinBudget
        }
    }
}

#[derive(Serialize)]
pub struct Bootstrap {
    pub seed: u64,
    pub resamples: usize,
    pub confidence: f64,
    pub method: &'static str,
}

impl Default for Bootstrap {
    fn default() -> Self {
        Self {
            seed: 20261207,
            resamples: 10_000,
            confidence: 0.95,
            method: "independent_percentile_ratio_of_medians",
        }
    }
}

#[derive(Serialize)]
pub struct Estimate {
    pub baseline_n: usize,
    pub candidate_n: usize,
    pub baseline_median: Option<f64>,
    pub candidate_median: Option<f64>,
    pub relative_delta: Option<f64>,
    pub denominator: Option<f64>,
    pub ratio_interval: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Verdict>,
    pub reason: Option<&'static str>,
}

impl Bootstrap {
    pub fn estimate(
        &self,
        baseline: &[u64],
        candidate: &[u64],
        budget: Option<f64>,
        incompatibility: Option<&'static str>,
    ) -> Estimate {
        let baseline_median = Distribution::of(baseline).median;
        let candidate_median = Distribution::of(candidate).median;
        let denominator = baseline_median;
        let relative_delta = match (incompatibility, baseline_median, candidate_median) {
            (None, Some(a), Some(b)) if a > 0.0 => Some((b - a) / a),
            _ => None,
        };
        let mut estimate = Estimate {
            baseline_n: baseline.len(),
            candidate_n: candidate.len(),
            baseline_median,
            candidate_median,
            relative_delta,
            denominator,
            ratio_interval: None,
            verdict: budget.map(|_| Verdict::Inconclusive),
            reason: incompatibility,
        };
        if estimate.reason.is_some() {
            return estimate;
        }
        if baseline.len() < 2 || candidate.len() < 2 {
            estimate.reason = Some("at least two eligible measured samples per side are required");
            return estimate;
        }
        if baseline.contains(&0) {
            estimate.reason = Some("a resampled baseline median can be zero");
            return estimate;
        }
        let mut rng = fastrand::Rng::with_seed(self.seed);
        let mut baseline_sample = vec![0; baseline.len()];
        let mut candidate_sample = vec![0; candidate.len()];
        let mut ratios = Vec::with_capacity(self.resamples);
        for _ in 0..self.resamples {
            let a = resampled_median(&mut rng, baseline, &mut baseline_sample);
            let b = resampled_median(&mut rng, candidate, &mut candidate_sample);
            ratios.push(b / a);
        }
        ratios.sort_unstable_by(f64::total_cmp);
        let tail = (1.0 - self.confidence) / 2.0;
        let low = percentile(&ratios, tail);
        let high = percentile(&ratios, 1.0 - tail);
        estimate.ratio_interval = Some([low, high]);
        if let Some(budget) = budget {
            estimate.verdict = Some(if low > 1.0 + budget {
                Verdict::Regressed
            } else if high < 1.0 - budget {
                Verdict::Improved
            } else if low >= 1.0 - budget && high <= 1.0 + budget {
                Verdict::WithinBudget
            } else {
                estimate.reason = Some("bootstrap interval crosses a budget bound");
                Verdict::Inconclusive
            });
        }
        estimate
    }
}

fn resampled_median(rng: &mut fastrand::Rng, values: &[u64], sample: &mut [u64]) -> f64 {
    for value in &mut *sample {
        *value = values[rng.usize(..values.len())];
    }
    let n = sample.len();
    let (left, middle, _) = sample.select_nth_unstable(n / 2);
    if n.is_multiple_of(2) {
        (*left.iter().max().expect("nonempty left half") as f64 + *middle as f64) * 0.5
    } else {
        *middle as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distribution_uses_interpolated_quartiles_and_a_declared_tail_cutoff() {
        let distribution = Distribution::of(&[30, 10, 40, 20]);
        assert_eq!(distribution.median, Some(25.0));
        assert_eq!(distribution.iqr, Some(15.0));
        assert_eq!((distribution.min, distribution.max), (Some(10), Some(40)));
        assert_eq!(Distribution::of(&[1, 2, 3]).iqr, None);
        assert_eq!(Distribution::of(&[1; 99]).p95, None);
        assert_eq!(Distribution::of(&[1; 100]).p95, Some(1.0));
    }
}
