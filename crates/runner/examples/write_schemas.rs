fn main() {
    for (name, schema) in [
        (
            "suite.schema.json",
            schemars::schema_for!(resut_bench::suite::Suite),
        ),
        (
            "run.schema.json",
            schemars::schema_for!(resut_bench::record::RunRecord),
        ),
    ] {
        std::fs::write(
            std::path::Path::new("schemas/benchmark/v1").join(name),
            serde_json::to_string_pretty(&schema).unwrap() + "\n",
        )
        .unwrap();
    }
}
