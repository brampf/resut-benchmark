# Historical u8 thresholds

The files matching `engine-mflux-*-u8*.toml` are historical inputs for
offline comparison of stored 8-bit runs. They stay at their original paths
with their original bytes so comparison can check the saved SHA-256
commitments. New model trials use BF16.
[Comparison details](../../docs/reports.md#8-bit-and-cross-precision-comparisons)
