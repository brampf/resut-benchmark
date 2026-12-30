fn main() {
    for (name, schema) in [
        (
            "schemas/benchmark/v1/suite.schema.json",
            schemars::schema_for!(resut_bench::suite::Suite),
        ),
        (
            "schemas/benchmark/v7/run.schema.json",
            schemars::schema_for!(resut_bench::record::RunRecord),
        ),
    ] {
        std::fs::write(name, serde_json::to_string_pretty(&schema).unwrap() + "\n").unwrap();
    }
}
