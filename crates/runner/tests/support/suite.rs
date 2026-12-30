pub fn without_other_cpu_limit(source: &str) -> String {
    const LIMIT: &str = "maximum_other_cpu_percent = 250\n";
    assert_eq!(
        source
            .split_inclusive('\n')
            .filter(|line| line.trim_start().starts_with("maximum_other_cpu_percent"))
            .collect::<Vec<_>>(),
        [LIMIT],
        "expected the calibrated CPU limit in the Engine suite fixture"
    );
    source.replacen(LIMIT, "", 1)
}
