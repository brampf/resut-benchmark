<h1 align="center">Resut Benchmark</h1>

<p align="center">
  <b>Is the new version really faster, or was the Mac just having a good day?</b><br>
  A command line tool for fair comparisons of local image generators.
</p>

<p align="center">
  <a href="#what-a-result-looks-like">Example</a> ·
  <a href="#try-it">Try it</a> ·
  <a href="docs/method.md">Method</a> ·
  <a href="docs/README.md">Documentation</a> ·
  <a href="https://github.com/brampf/resut-engine">Engine</a> ·
  <a href="https://github.com/brampf/resut-studio">Studio app</a>
</p>

Timing one picture with a stopwatch is easy. It is also nearly worthless. The first
picture takes longer than the second, a warm Mac can be slower than a cool one, and a busy program in the
background can hide the very improvement you hoped to see.

Resut Benchmark runs the same job through different programs or versions, takes care of these
traps, and keeps the evidence. If the numbers do not allow a conclusion, it says so.

## What a result looks like

FLUX.2 klein, 512 × 512, four steps, full precision, on an M5 Pro with 64 GB, 1 January 2027:

| Program | Median | Fastest – slowest | Pictures |
|---|---:|---:|---:|
| [Resut Engine](https://github.com/brampf/resut-engine) 0.7.0, model already loaded | **2.49 s** | 2.21 – 2.62 s | 15 |
| Resut Engine 0.7.0, first picture after start | 3.88 s | 3.84 – 3.95 s | 3 |
| MFLUX 0.24.0, loads for every picture | 3.98 s | 3.91 – 4.18 s | 15 |
| Diffusers 0.43.0, loads for every picture | 9.25 s | 9.17 – 9.49 s | 15 |

The two Engine rows show why one number is not enough. For a first picture, the Engine and MFLUX are
close. But the two are not quite the same: the Engine's service was already running, while MFLUX's time includes
starting the program. Draw a second picture, and the Engine is clearly ahead, because it keeps the model ready. [What else to consider about this run](https://github.com/brampf/resut-engine/blob/main/docs/performance.md#compared-with-other-tools)

Every run becomes a single HTML page with the pictures side by side, all timings, the state of the Mac and what
was left out. It works offline. **It is meant for you:** it contains your prompts and details about your Mac. To show results to
others, use the [evidence export](docs/export.md), which leaves out prompts, local paths and diagnostics.

[Engine versions compared so far](docs/improvements.md)

## What it does for you

- **Takes turns.** A, B, B, A, so that a warming Mac does not favour one side.
- **Separates first and next.** Starting, loading and drawing are never mixed into one average.
- **Watches the Mac.** Memory pressure, heat, swapping and busy programs are recorded. The supplied Engine comparisons leave out
  pictures that other programs disturbed, and say how many. [What counts and what does not](docs/method.md#trap-3-something-else-is-running)
- **Asks for the limits first.** If you want a verdict, you write down what counts as "slower" before the run, and it is
  sealed with a checksum. Without limits you still get a full report.
- **Can say "I don't know".** Verdicts are `improved`, `within_budget`, `regressed` or `inconclusive`.
- **Shows the pictures.** Fast and wrong is not fast.
- **Packs the evidence.** Results can be exported and verified on another computer.

[The method in plain words](docs/method.md)

## What it can compare

| Program | How | Models |
|---|---|---|
| Resut Engine 0.1 – 0.7 | Versions against each other, or against other programs | FLUX.2 klein, Z-Image Turbo, Qwen-Image-2.1 Turbo, FLUX 3 Image Klein |
| MFLUX 0.24.0 | One picture per start | FLUX.2 klein, Z-Image Turbo¹ |
| Diffusers 0.43.0 | One picture per start | FLUX.2 klein, Z-Image Turbo¹ |
| Built-in mock | For trying things out, needs no model and no GPU | – |

¹ Z-Image Turbo with these two is only used to study memory. There is no speed comparison yet.

The Engine is optional. The comparison of MFLUX and Diffusers runs without it.

## Try it

You need an Apple silicon Mac and [Rust](https://rustup.rs). This example uses the mock, so it takes seconds and
downloads no model. Building fetches the Rust packages the first time.

```sh
git clone https://github.com/brampf/resut-benchmark.git
cd resut-benchmark
export CARGO_TARGET_DIR="$PWD/build/target"
cargo build --locked --workspace
bench="$CARGO_TARGET_DIR/debug/resut-bench"

# Fill in the paths of the example suite.
fixtures="$PWD/schemas/benchmark/v1/fixtures"
work=$(mktemp -d "$PWD/build/mock-run.XXXXXX")
sed -e "s|/example/mock-provider|$CARGO_TARGET_DIR/debug/mock-provider|" \
    -e "s|/example/|$fixtures/|" "$fixtures/suite.toml" > "$work/suite.toml"
export RESUT_BENCH_DATA_ROOT="$work/data"

"$bench" run --suite "$work/suite.toml"
"$bench" runs list
```

Then make a report with the run ID from the output:

```sh
"$bench" report RUN_ID --format html > build/report.html
```

Next: [all commands](docs/running.md) · [real comparisons with real models](docs/comparisons.md)

## The Resut family

| | What it does |
|---|---|
| [**Resut Engine**](https://github.com/brampf/resut-engine) | Draws the pictures. Written from scratch in Swift and Metal. |
| [**Resut Studio**](https://github.com/brampf/resut-studio) | The Mac app: describe a picture, choose a model, keep a history. |
| **Resut Benchmark** (here) | Measures, compares and keeps the evidence. |

Benchmark comes from the same people as the Engine, so healthy doubt is in order. That is why it shares no
code with the Engine, controls it only through its public command line, treats all programs by the same
rules and publishes [its method](docs/method.md) and raw formats.

## Good to know

- You build it from source. There is no ready-made download.
- It measures speed and memory. It does not score how beautiful a picture is.
- Memory figures of different programs are often not comparable, and the reports say where.
- Reference results come from one Mac. Yours will differ.
- Real comparisons need 64 GB of memory in the supplied suites, several minutes and a Mac that is left alone.

## Documentation

| | |
|---|---|
| [Method](docs/method.md) | How a fair comparison works, in plain words |
| [Build and run](docs/running.md) | All commands, from validation to evidence |
| [Real comparisons](docs/comparisons.md) | Engine versions, MFLUX, Diffusers, each model |
| [Reports and verdicts](docs/reports.md) | What the numbers and labels mean |
| [Results by version](docs/improvements.md) | How the Engine has developed |
| [Host policy](docs/host-policy.md) | Which conditions are checked, and the settings |

For contributors: [develop and verify](docs/development.md) ·
[requirements](docs/requirements/Resut_Benchmark_Requirements.md) ·
[adapters](docs/adapters/) · [plan](PLAN.md) · [agent instructions](AGENTS.md)

AI agents wrote the code, and a person made the decisions. [How Resut was made](https://github.com/brampf/resut-engine/blob/main/docs/development-process.md)

[Changes](CHANGELOG.md) · [MIT License](LICENSE) · [Notices](THIRD_PARTY_NOTICES.md)
