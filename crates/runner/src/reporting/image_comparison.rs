use crate::{
    bench_error::{Error, Result},
    record::Artifact,
    store::Store,
};
use resut_bench_reporting::{Case, Image, Phase, Trial};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const IMAGE_REVIEW: &str = "Channel differences and PSNR are descriptive and have no effect on the performance verdict. A person must inspect the images to assess quality.";

#[derive(Serialize)]
pub(super) struct ImageComparison {
    case: Case,
    baseline: ImageSet,
    candidate: ImageSet,
    matching_png: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    difference: Option<ChannelDifference>,
    #[serde(skip_serializing_if = "Option::is_none")]
    difference_unavailable: Option<&'static str>,
}

#[derive(Serialize)]
struct ImageSet {
    one_png_hash: bool,
    png_hashes: Vec<String>,
}

#[derive(Serialize)]
struct ChannelDifference {
    baseline_sha256: String,
    candidate_sha256: String,
    max_absolute_channel_difference: u8,
    mean_absolute_channel_difference: f64,
    psnr_db: Option<f64>,
}

pub(super) fn compare(
    store: &Store,
    case: Case,
    baseline: &[Trial],
    candidate: &[Trial],
    (baseline_dimensions, candidate_dimensions): ((u32, u32), (u32, u32)),
) -> Result<ImageComparison> {
    let baseline = images(baseline);
    let candidate = images(candidate);
    let matching_png = (!baseline.is_empty() && !candidate.is_empty()).then(|| {
        baseline.len() == 1 && candidate.len() == 1 && baseline.keys().eq(candidate.keys())
    });

    // Report all hashes. If output varies, measure one documented, deterministic
    // differing pair instead of decoding every combination of outputs.
    let pair = baseline.values().find_map(|a| {
        candidate
            .values()
            .find(|b| a.sha256 != b.sha256)
            .map(|b| (*a, *b))
    });
    let same_dimensions = baseline_dimensions == candidate_dimensions;
    let difference = pair
        .filter(|_| same_dimensions)
        .map(|(a, b)| channel_difference(store, a, b, baseline_dimensions))
        .transpose()?;
    let image_set = |images: BTreeMap<&str, &Image>| ImageSet {
        one_png_hash: images.len() == 1,
        png_hashes: images.keys().map(|hash| (*hash).to_owned()).collect(),
    };
    Ok(ImageComparison {
        case,
        baseline: image_set(baseline),
        candidate: image_set(candidate),
        matching_png,
        difference,
        difference_unavailable: (pair.is_some() && !same_dimensions)
            .then_some("image dimensions differ"),
    })
}

fn images(trials: &[Trial]) -> BTreeMap<&str, &Image> {
    eligible(trials)
        .filter_map(|trial| trial.image.as_ref())
        .map(|image| (image.sha256.as_str(), image))
        .collect()
}

fn is_generation(phase: Phase) -> bool {
    matches!(
        phase,
        Phase::ModelCold | Phase::Warm | Phase::FirstJob | Phase::FollowUpJob
    )
}

fn eligible(trials: &[Trial]) -> impl Iterator<Item = &Trial> {
    trials
        .iter()
        .filter(|trial| trial.exclusions.is_empty() && is_generation(trial.phase))
}

pub(super) type Cases = BTreeMap<Case, BTreeMap<String, Vec<Trial>>>;

pub(super) fn generation_phases(cases: &Cases, instance: &str) -> impl Iterator<Item = Phase> {
    cases
        .values()
        .filter_map(move |instances| instances.get(instance))
        .flatten()
        .map(|trial| trial.phase)
        .filter(|phase| is_generation(*phase))
}

pub(super) fn optimizations(cases: &Cases, instance: &str) -> Result<Option<serde_json::Value>> {
    let mut optimizations = None;
    for trial in cases
        .values()
        .filter_map(|instances| instances.get(instance))
        .flat_map(|trials| eligible(trials))
    {
        let value = &trial.effective_settings["reported"]["optimizations"];
        if optimizations.get_or_insert(value) != &value {
            return Err(Error::new(
                "inconsistent_optimizations",
                format!(
                    "eligible trials for {instance} report different effective Engine optimizations"
                ),
            ));
        }
    }
    Ok(optimizations.cloned())
}

pub(super) fn cases(baseline: &Cases, candidate: &Cases) -> BTreeSet<Case> {
    baseline
        .keys()
        .chain(candidate.keys())
        .filter(|case| case.seed.is_some())
        .cloned()
        .collect()
}

fn channel_difference(
    store: &Store,
    a: &Image,
    b: &Image,
    (width, height): (u32, u32),
) -> Result<ChannelDifference> {
    let decode = |image: &Image| {
        let bytes = store.read_object(&Artifact {
            sha256: image.sha256.clone(),
            bytes: image.bytes,
        })?;
        resut_bench_adapters::decode_png_rgbx(&bytes, width, height)
            .map_err(|error| Error::new("integrity_failed", error.detail))
    };
    let baseline = decode(a)?;
    let candidate = decode(b)?;
    let mut max = 0;
    let mut sum = 0_u64;
    let mut squared = 0_u64;
    let (baseline_pixels, _) = baseline.as_chunks::<4>();
    let (candidate_pixels, _) = candidate.as_chunks::<4>();
    for (a, b) in baseline_pixels.iter().zip(candidate_pixels) {
        for channel in 0..3 {
            let difference = a[channel].abs_diff(b[channel]);
            max = max.max(difference);
            sum += u64::from(difference);
            squared += u64::from(difference).pow(2);
        }
    }
    let channels = f64::from(width) * f64::from(height) * 3.0;
    Ok(ChannelDifference {
        baseline_sha256: a.sha256.clone(),
        candidate_sha256: b.sha256.clone(),
        max_absolute_channel_difference: max,
        mean_absolute_channel_difference: sum as f64 / channels,
        // A zero pixel difference under distinct PNG encodings has infinite PSNR.
        psnr_db: (squared > 0)
            .then(|| 10.0 * (255.0_f64.powi(2) * channels / squared as f64).log10()),
    })
}
