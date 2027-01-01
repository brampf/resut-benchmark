use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::Write,
    mem::{MaybeUninit, size_of},
    os::{
        fd::FromRawFd,
        unix::{fs::PermissionsExt, process::CommandExt},
    },
    path::{Path, PathBuf},
    process::{self, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const MODEL: &str = "black-forest-labs/FLUX.2-klein-4B";
const REVISION: &str = "e7b7dc27f91deacad38e78976d1f2b499d76a294";
const Z_MODEL: &str = resut_bench_adapters::Z_IMAGE_MODEL;
const Z_REVISION: &str = resut_bench_adapters::Z_IMAGE_REVISION;
const PNG: &[u8] = include_bytes!("../../../../tests/fixtures/engine/solid-512.png");

const QWEN_MODEL: &str = "Qwen/Qwen-Image-2.1-Turbo";
const QWEN_REVISION: &str = "fc13ba1986fcb905854dc8de2f52eee395f49b5b";
const FLUX3_MODEL: &str = "black-forest-labs/flux-3-image-klein";
const FLUX3_REVISION: &str = "3b767ff9b5261d71645e2ec49d87d298d955238d";

fn qwen_document(field: &str) -> Value {
    let capture: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/engine/qwen-turbo.json"
    ))
    .unwrap();
    capture[field].clone()
}

fn version(scenario: &str) -> &str {
    match scenario {
        scenario if scenario.ends_with("v07") => "0.7.1",
        "flux3_old" => "0.3.0",
        "flux3_baseline" => "0.4.0",
        "flux3_v06" | "study_switch_v06" => "0.6.0",
        "qwen_v06" => "0.6.9",
        scenario if scenario.starts_with("flux3_") => "0.5.0",
        "qwen_old" => "0.4.0",
        "qwen_future" | "new_version" => "0.8.0",
        scenario if scenario.starts_with("qwen_") => "0.5.0",
        "old_version" => "0.0.9",
        "v02" => "0.2.9",
        "v03" => "0.3.0",
        "v04"
        | "wrong_source"
        | "cache_error"
        | "receipts"
        | "receipts_slow_generate"
        | "slow_explicit_probe" => "0.4.0",
        "v05" | "v05_retired" | "v05_retired_only" | "v05_variable_image" | "study_switch_v05" => {
            "0.5.0"
        }
        "wide_minor" => "0.50.0",
        "wide_minor_v06" => "0.60.0",
        "new_major" => "1.5.0",
        _ => "0.1.0",
    }
}

fn example(file: &str, label: &str) -> Value {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/engine/v1/fixtures");
    let cases: Vec<Value> =
        serde_json::from_slice(&fs::read(dir.join(format!("{file}.json"))).unwrap()).unwrap();
    cases
        .into_iter()
        .find(|value| value["label"] == label && value["valid"] == true)
        .unwrap()["instance"]
        .clone()
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn required_path(var: &str) -> PathBuf {
    PathBuf::from(env::var_os(var).unwrap())
}

fn output(value: Value) {
    // SAFETY: the fixture launcher passes FD 3 as the exclusive machine stdout.
    let mut machine = unsafe { fs::File::from_raw_fd(3) };
    writeln!(machine, "{value}").unwrap();
}

fn build(binary: &Path) -> Value {
    let mut document = example("build-identity", "version-with-build-metadata");
    let index = env::var("FIXTURE_INDEX").unwrap();
    let scenario = env::var("FIXTURE_SCENARIO").unwrap();
    document["git_commit"] = json!(if index == "0" || scenario == "instrumentation" {
        "a".repeat(40)
    } else {
        "b".repeat(40)
    });
    document["dirty"] = json!(index == "1" && scenario != "instrumentation");
    if scenario == "instrumentation" {
        document["variant"] = json!("observable");
        document["features"] = json!(["telemetry"]);
    }
    match scenario.as_str() {
        "benign_flags" => document["compiler_flags"] = json!(["-O", "-g"]),
        "private_flags" => {
            document["compiler_flags"] = json!(["--remap-path-prefix=/private/fixture=public"]);
        }
        _ => {}
    }
    document["engine_version"] = json!(version(&scenario));
    if scenario.ends_with("v07") {
        document["toolchain"] = json!("Apple Swift version 6.3");
    }
    document["binary_sha256"] = json!(digest(&fs::read(binary).unwrap()));
    document
}

fn daemon_status(state: &str, binary: &Path) -> Value {
    let mut status = example("daemon-status", "ready-with-work");
    status["engine"] = build(binary);
    status["state"] = json!(state);
    status["waiting_jobs"] = json!(0);
    status.as_object_mut().unwrap().remove("active_job");
    status
}

fn ipc(reply: Value) -> Value {
    let mut document = example("ipc-response", "accepted");
    document["reply"] = reply;
    document
}

fn fixture_png(scenario: &str, first: bool) -> (&'static [u8], u32) {
    if scenario.starts_with("qwen_") {
        (
            include_bytes!("../../../../tests/fixtures/engine/solid-640.png"),
            640,
        )
    } else if scenario.starts_with("flux3_") {
        let png: &[u8] = if matches!(scenario, "flux3_baseline" | "flux3_identical")
            || (scenario == "flux3_variable" && first)
        {
            include_bytes!("../../../../tests/fixtures/engine/flux3-baseline.png")
        } else {
            include_bytes!("../../../../tests/fixtures/engine/flux3-candidate.png")
        };
        (png, 512)
    } else if scenario == "v05_variable_image" && first {
        (
            include_bytes!("../../../../tests/fixtures/engine/flux3-candidate.png"),
            512,
        )
    } else {
        (PNG, 512)
    }
}

fn artifact(scenario: &str, first: bool) -> Value {
    let (png, size) = fixture_png(scenario, first);
    json!({
        "id": "image-fixture", "media_type": "image/png", "size_bytes": png.len(),
        "sha256": digest(png), "image": {"width": size, "height": size}
    })
}

fn flux3_result(request: &Value, scenario: &str, first: bool) -> (Value, Value) {
    let weights = ["bf16", "bf16", "f32", "f32", "f32"];
    let mut precision: Vec<_> = ["text_encoder", "denoiser", "scheduler", "vae", "pixels"]
        .into_iter().zip(weights)
        .map(|(component, weights)| json!({
            "component": component, "weights": weights, "arithmetic": "f32", "accumulator": "f32",
        }))
        .collect();
    if scenario == "flux3_wrong_weights" {
        precision[3]["weights"] = json!("bf16");
    }
    let accelerated = scenario != "flux3_baseline" && !(scenario == "flux3_inconsistent" && first);
    let optimizations = if accelerated {
        json!({"accelerated_fp32_products": true})
    } else {
        json!({})
    };
    let settings = json!({
        "model": FLUX3_MODEL, "revision": FLUX3_REVISION,
        "width": request["width"], "height": request["height"], "seed": request["seed"],
        "profile": "reference", "steps": 16, "guidance": 0.0, "scheduler": "flux3_flow_map",
        "hardware_path": "apple_metal_mlx", "precision": precision, "optimizations": optimizations,
    });
    let stage = |stage: &str, value, source: &str| {
        json!({
            "metric": "stage_duration_ns", "unit": "nanoseconds", "stage": stage, "source": source,
            "observation": {"availability": "measured", "value": value,
                            "method": {"aggregation": "duration", "clock": "host_monotonic"}},
        })
    };
    let mut measurements = vec![
        json!({
            "metric": "mlx_active_bytes", "unit": "bytes", "source": "mlx_allocator",
            "observation": {"availability": "measured", "value": 0.0,
                            "method": {"aggregation": "instant", "clock": "host_monotonic"}},
        }),
        json!({
            "metric": "mlx_peak_bytes", "unit": "bytes", "source": "mlx_allocator",
            "observation": {"availability": "measured", "value": 2000.0,
                            "method": {"aggregation": "high_water", "clock": "host_monotonic"}},
        }),
        json!({
            "metric": "model_cache_hit", "unit": "count", "source": "resut_daemon", "stage": "model_load",
            "observation": {"availability": "measured", "value": u8::from(!first),
                            "method": {"aggregation": "instant", "clock": "none"}},
        }),
        stage("text_encoder", 100, "resut_pipeline"),
        stage("vae", 100, "resut_pipeline"),
        stage("run", 2000, "resut_daemon"),
    ];
    measurements.extend((1..=16).map(|step| {
        stage(
            &format!("denoising_step_{step:02}"),
            step * 10,
            "resut_pipeline",
        )
    }));
    (settings, json!(measurements))
}

fn result(request: Value, daemon: &Path, scenario: &str, first: bool) -> Value {
    let mut document = example("generation-result", "succeeded");
    document["engine"] = build(daemon);
    let outcome = &mut document["outcome"];
    outcome["outputs"] = json!([artifact(scenario, first)]);
    if scenario.starts_with("qwen_") {
        let captured = qwen_document(if first {
            "first_result"
        } else {
            "follow_up_result"
        });
        outcome["effective_settings"] = captured["effective_settings"].clone();
        outcome["measurements"] = captured["measurements"].clone();
        let settings = &mut outcome["effective_settings"];
        match scenario {
            "qwen_nonzero_guidance" => settings["guidance"] = json!(1.0),
            "qwen_mixed_weights" => settings["precision"][3]["weights"] = json!("f32"),
            "qwen_unknown_component" => settings["precision"][4]["component"] = json!("extra"),
            "qwen_missing_observations" => {
                settings["precision"].as_array_mut().unwrap().pop();
            }
            "qwen_missing_component" => {
                settings["precision"].as_array_mut().unwrap().remove(0);
            }
            _ => {}
        }
        let rows = outcome["measurements"].as_array_mut().unwrap();
        match scenario {
            "qwen_wrong_first_hit" | "qwen_wrong_follow_up_hit"
                if first == (scenario == "qwen_wrong_first_hit") =>
            {
                let hit = rows
                    .iter_mut()
                    .find(|row| row["metric"] == "model_cache_hit")
                    .unwrap();
                hit["observation"]["value"] = json!(u8::from(first));
            }
            "qwen_missing_observations" => rows.retain(|row| {
                row["metric"] != "model_cache_hit"
                    && row["metric"] != "mlx_cache_bytes"
                    && !(row["metric"] == "stage_duration_ns"
                        && ["text_encoder", "denoising_step_08"]
                            .contains(&row["stage"].as_str().unwrap_or_default()))
            }),
            "qwen_zero_peak" => {
                let peak = rows
                    .iter_mut()
                    .find(|row| row["metric"] == "mlx_peak_bytes")
                    .unwrap();
                peak["observation"]["value"] = json!(0);
            }
            _ => {}
        }
        return document;
    }
    if scenario.starts_with("flux3_") {
        let (settings, measurements) = flux3_result(&request, scenario, first);
        outcome["effective_settings"] = settings;
        outcome["measurements"] = measurements;
        return document;
    }
    let settings = &mut outcome["effective_settings"];
    for field in ["model", "revision", "width", "height", "seed", "profile"] {
        settings[field] = request[field].clone();
    }
    for field in ["steps", "guidance", "scheduler"] {
        settings[field] = request["parameters"][field].clone();
    }
    if scenario == "v05_variable_image" {
        settings["optimizations"] = json!({"fixture_optimization": true});
    }
    let component = |name: &str, weights: &str| json!({"component": name, "weights": weights, "arithmetic": "bf16", "accumulator": "f32"});
    match scenario {
        "engine_precision" => {
            settings["precision"] = json!(
                ["text_encoder", "denoiser", "scheduler", "vae", "pixels"]
                    .map(|name| component(name, "bf16"))
            );
        }
        "mixed_precision" => {
            settings["precision"] =
                json!([component("transformer", "bf16"), component("vae", "f16")]);
        }
        "numeric_settings" => {
            for field in ["width", "height", "steps"] {
                settings[field] = json!(settings[field].as_f64().unwrap());
            }
            settings["guidance"] = json!(1);
        }
        _ => {}
    }
    let measurement = |metric: &str, observation| {
        json!({
            "metric": metric, "unit": "bytes", "source": "mlx_allocator", "stage": "generation",
            "observation": observation
        })
    };
    let measured = |value, aggregation| {
        json!({
            "availability": "measured", "value": value,
            "method": {"aggregation": aggregation, "clock": "none"}
        })
    };
    outcome["measurements"] = json!([
        measurement("mlx_peak_bytes", measured(1234, "high_water")),
        measurement("mlx_active_bytes", measured(900, "instant")),
        measurement("mlx_cache_bytes", measured(99, "instant")),
        {"metric":"estimated_peak_bytes","unit":"bytes","source":"admission","stage":"admission",
         "observation":{"availability":"estimated","value":2000,"reason":"fixture plan",
                        "method":{"aggregation":"instant","clock":"none"}}},
    ]);
    document
}

// These watchdogs bound broken handshakes, including waits across several CLI calls.
pub(super) const FIXTURE_WAIT: Duration = Duration::from_secs(60);

fn wait_until(condition: impl FnMut() -> bool) {
    wait_for_state(FIXTURE_WAIT, condition);
}

fn wait_for_state(timeout: Duration, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + timeout;
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "fixture did not reach expected state"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

fn holder_exited(pid: libc::pid_t) -> bool {
    let mut info = MaybeUninit::<libc::proc_bsdinfo>::uninit();
    let size = size_of::<libc::proc_bsdinfo>() as libc::c_int;
    // SAFETY: proc_pidinfo receives a writable buffer of the declared size.
    let bytes = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        )
    };
    if bytes == size {
        // SAFETY: the kernel filled the entire structure.
        return unsafe { info.assume_init() }.pbi_status == libc::SZOMB;
    }
    // SAFETY: signal zero checks existence and sends no signal.
    (unsafe { libc::kill(pid, 0) }) == -1
        && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
}

pub(super) fn daemon_present(runtime: &Path) -> bool {
    runtime.join("pid").exists() || runtime.join("pid-2").exists()
}

fn daemon_command(daemon: &Path) -> Command {
    let mut command = Command::new(daemon);
    command
        .args([
            "--ignored",
            "--exact",
            "engine_stand_in::fixture_daemon",
            "--nocapture",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

#[test]
#[ignore = "stand-in CLI, invoked by the paired Engine tests"]
fn fixture_cli() {
    // SAFETY: the launcher passes the fixture output as its open FD 3. The
    // daemon must not inherit that pipe or delay the startup CLI's EOF.
    assert_eq!(
        unsafe { libc::fcntl(3, libc::F_SETFD, libc::FD_CLOEXEC) },
        0
    );
    let root = required_path("FIXTURE_ROOT");
    let exe = required_path("FIXTURE_EXE");
    let runtime = required_path("RESUT_RUNTIME_ROOT");
    let data = required_path("RESUT_DATA_ROOT");
    assert!(runtime.starts_with(&root) && data.starts_with(&root));
    assert_ne!(runtime, data);
    for path in [&runtime, &data] {
        assert_eq!(
            fs::metadata(path).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
    let store = required_path("RESUT_MODEL_STORE_ROOT");
    let cache_store = store == runtime.with_file_name("model-store");
    let hub = required_path("HF_HUB_CACHE");
    assert!(cache_store || store == root.join("fixture-store"));
    if cache_store {
        assert_eq!(hub, root.join("fixture-hub"));
        assert!(fs::read_dir(&store).unwrap().next().is_none());
        assert_eq!(
            fs::metadata(&store).unwrap().permissions().mode() & 0o777,
            0o700
        );
    } else {
        assert_eq!(hub, runtime.with_file_name("empty-hub"));
        assert!(fs::read_dir(&hub).unwrap().next().is_none());
        assert_eq!(
            fs::metadata(&hub).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
    assert_eq!(env::var("HF_HUB_OFFLINE").unwrap(), "1");
    assert_eq!(env::var("TRANSFORMERS_OFFLINE").unwrap(), "1");
    let daemon = exe.with_file_name("resutd");
    let scenario = env::var("FIXTURE_SCENARIO").unwrap();
    let minor: u32 = version(&scenario)
        .split('.')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let modern = minor >= 3;
    let installed_precisions = |state: &str| {
        let mut rows = vec![json!({
            "precision": "bf16",
            "profile": "reference",
            "source": if cache_store && scenario != "wrong_source" {
                "hugging_face_cache"
            } else {
                "engine_store"
            },
            "state": state,
            "store_bytes": if cache_store { 0 } else { 1 },
        })];
        if scenario.starts_with("v05_retired") {
            assert!(!cache_store);
            if scenario == "v05_retired_only" {
                rows.clear();
            }
            let fixture = example("ipc-response", "retired-installed-precision");
            rows.insert(
                0,
                fixture["reply"]["models"][0]["installed_precisions"][0].clone(),
            );
        }
        rows
    };
    let action = env::var("FIXTURE_ACTION").unwrap();
    let subcommand = env::var("FIXTURE_SUB").unwrap();
    let operand = env::var("FIXTURE_VALUE").unwrap();
    let index = env::var("FIXTURE_INDEX").unwrap();
    let mut log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join(format!("log-{index}")))
        .unwrap();
    writeln!(log, "{action} {}", runtime.display()).unwrap();
    let probe = runtime.join("version-checked").exists();
    let receipts = data.join("model-verification");
    let receipt = receipts.join("fixture-pin").join("receipt");
    let tests_receipts = scenario.starts_with("receipts");
    if matches!(
        action.as_str(),
        "capabilities" | "generate" | "model" | "artifact" | "measurement"
    ) && !daemon_present(&runtime)
    {
        let mut error = example("structured-error", "unavailable");
        error["message"] = json!("daemon is stopped; run resut start");
        output(error);
        process::exit(4);
    }
    let value = match action.as_str() {
        "--version" => {
            fs::write(runtime.join("version-checked"), b"version").unwrap();
            build(&exe)
        }
        "capabilities" => {
            if scenario == "slow_explicit_probe" && probe {
                thread::sleep(Duration::from_millis(2500));
            }
            if tests_receipts && cache_store && !receipt.exists() {
                assert!(probe);
                writeln!(log, "verify {}", runtime.display()).unwrap();
                thread::sleep(Duration::from_millis(2500));
                for dir in [&receipts, &receipts.join("fixture-pin")] {
                    fs::create_dir(dir).unwrap();
                    fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
                }
                fs::write(&receipt, b"verified pin").unwrap();
                fs::set_permissions(&receipt, fs::Permissions::from_mode(0o600)).unwrap();
                // Only the receipt tree can seed another data root.
                fs::write(data.join("probe-only"), b"probe data").unwrap();
            }
            let mut capabilities = example("capabilities", "minimal");
            capabilities["engine"] = build(&daemon);
            let model = &mut capabilities["models"][0];
            model["model"] = json!(MODEL);
            model["revision"] = json!(REVISION);
            model["schedulers"] = json!(["flux2_euler"]);
            model["guidance"] = json!({"min": 1.0, "max": 1.0});
            if minor >= 5 {
                let state = if scenario == "v05_retired_only" {
                    "error"
                } else {
                    "available"
                };
                model["state"] = json!(state);
                model["installed_precisions"] = json!(installed_precisions(state));
            }
            if scenario.starts_with("lease_") && scenario != "lease_status" {
                model["admissible_max_square"] = json!(1024);
            }
            if scenario == "unsupported" {
                model["precision"] = json!(["f16"]);
            }
            if scenario == "new_revision" {
                capabilities["interfaces"]["cli"] = json!([2]);
            }
            if scenario == "new_discovery" {
                capabilities["discovery_revision"] = json!(2);
            }
            if scenario.starts_with("study_switch") {
                let mut z_image = capabilities["models"][0].clone();
                z_image["model"] = json!(Z_MODEL);
                z_image["revision"] = json!(Z_REVISION);
                z_image["schedulers"] = json!(["fixture_z_euler"]);
                z_image["guidance"] = json!({"min": 0.0, "max": 0.0});
                capabilities["models"].as_array_mut().unwrap().push(z_image);
            }
            if scenario.starts_with("qwen_") {
                assert!(cache_store);
                capabilities["models"] = json!([qwen_document("capability")]);
            }
            if scenario.starts_with("flux3_") {
                assert!(cache_store);
                let mut model = qwen_document("capability");
                model["model"] = json!(FLUX3_MODEL);
                model["revision"] = json!(FLUX3_REVISION);
                model["schedulers"] = json!(["flux3_flow_map"]);
                model["steps"] = json!({"min": 16, "max": 16});
                model["width"]["multiple_of"] = json!(16);
                model["height"]["multiple_of"] = json!(16);
                model["max_prompt_tokens"] = json!(8192);
                model["installed_precisions"][0]["admissible_max_square"] = json!(2048);
                capabilities["models"] = json!([model]);
            }
            capabilities
        }
        "start" => {
            if tests_receipts && cache_store && (!probe || index == "1") {
                assert_eq!(fs::read(&receipt).unwrap(), b"verified pin");
                for (path, mode) in [
                    (&receipts, 0o700),
                    (&receipts.join("fixture-pin"), 0o700),
                    (&receipt, 0o600),
                ] {
                    assert_eq!(
                        fs::metadata(path).unwrap().permissions().mode() & 0o777,
                        mode
                    );
                }
                assert!(!data.join("probe-only").exists());
                writeln!(log, "seeded {}", runtime.display()).unwrap();
            } else {
                assert!(!receipts.exists());
            }
            let mut starts = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(root.join("starts"))
                .unwrap();
            if probe {
                writeln!(starts, "probe start {index}").unwrap();
            } else {
                writeln!(starts, "{index}").unwrap();
            }
            fs::create_dir(data.join("objects")).unwrap();
            if !probe && matches!(scenario.as_str(), "detached" | "detached_pair") {
                let count = if scenario == "detached" { "1" } else { "2" };
                fs::write(runtime.join("launch-detached"), count).unwrap();
                wait_until(|| {
                    runtime.join("pid").exists() && (count == "1" || runtime.join("pid-2").exists())
                });
                output(daemon_status("ready", &daemon));
                return;
            }
            let mut command = daemon_command(&daemon);
            if (!probe && ["escaped", "orphan"].contains(&scenario.as_str()))
                || (probe && scenario == "probe_cannot_stop")
            {
                // SAFETY: setsid has no allocation or other non-async-safe operations.
                unsafe {
                    command.pre_exec(|| {
                        if libc::setsid() < 0 {
                            return Err(std::io::Error::last_os_error());
                        }
                        Ok(())
                    })
                };
            }
            let mut daemon_child = command.spawn().unwrap();
            wait_until(|| {
                assert!(
                    daemon_child.try_wait().unwrap().is_none(),
                    "stand-in daemon exited"
                );
                runtime.join("pid").exists()
            });
            // Keep the parent around for several real process-tree observations.
            thread::sleep(Duration::from_millis(35));
            let mut status = daemon_status("ready", &daemon);
            if scenario == "lease_status" {
                status["measurement_lease"] = Value::Null;
            }
            status
        }
        "measurement" if subcommand == "lock" => {
            assert!(!probe, "lease should cover measured work only");
            assert_eq!(env::var("FIXTURE_OPTION").unwrap(), "--ttl-seconds");
            assert_eq!(env::var("FIXTURE_TTL").unwrap(), "3600");
            if scenario == "lease_refused" {
                output(example("structured-error", "unavailable"));
                process::exit(4);
            }
            fs::write(runtime.join("holder-pid"), process::id().to_string()).unwrap();
            let mut status = daemon_status("ready", &daemon);
            status["measurement_lease"] = json!({
                "holder": operand, "acquired_unix_ms": 1000, "expires_unix_ms": 3601000,
            });
            output(status);
            if scenario == "lease_lost" {
                wait_until(|| runtime.join("generating").exists());
                return;
            }
            loop {
                thread::park();
            }
        }
        "model" if subcommand == "list" => {
            let model = |id, revision, resident| {
                let state = if resident { "resident" } else { "available" };
                let mut model = json!({
                    "model": id, "revision": revision,
                    "state": state,
                    "referenced": false, "store_bytes": 1
                });
                if modern {
                    if scenario == "cache_error" {
                        model["state"] = json!("error");
                    } else {
                        if scenario == "v05_retired_only" {
                            model["state"] = json!("error");
                        }
                        model["cache_bytes"] = json!(if cache_store { 128 } else { 0 });
                        model["installed_precisions"] = json!(installed_precisions(state));
                    }
                }
                model
            };
            let resident = fs::read_to_string(runtime.join("resident")).unwrap_or_default();
            let models = if scenario.starts_with("qwen_") {
                vec![qwen_document(
                    if (resident.is_empty() || scenario == "qwen_lost_handle")
                        && scenario != "qwen_preexisting_handle"
                    {
                        "first_inventory"
                    } else {
                        "follow_up_inventory"
                    },
                )]
            } else if scenario.starts_with("flux3_") {
                vec![model(FLUX3_MODEL, FLUX3_REVISION, !resident.is_empty())]
            } else if scenario.starts_with("study_switch") {
                // Both models can become resident; Z-Image evicts Klein when loaded.
                vec![
                    model(MODEL, REVISION, resident.contains("klein")),
                    model(Z_MODEL, Z_REVISION, resident.contains("z-image")),
                ]
            } else {
                vec![model(MODEL, REVISION, !resident.is_empty())]
            };
            ipc(json!({"kind": "models", "models": models}))
        }
        "generate" if subcommand == "--request" => {
            if scenario == "receipts_slow_generate" {
                thread::sleep(Duration::from_millis(2500));
            }
            if [
                "resource_refused",
                "unsupported_capability",
                "incompatible_version",
            ]
            .contains(&scenario.as_str())
            {
                let fixture = example("structured-error", &scenario);
                output(fixture);
                process::exit(if scenario == "resource_refused" { 7 } else { 3 });
            }
            fs::write(runtime.join("generating"), b"running").unwrap();
            if scenario == "lease_lost" {
                let pid = fs::read_to_string(runtime.join("holder-pid"))
                    .unwrap()
                    .parse()
                    .unwrap();
                // A zombie has exited even though the runner has yet to reap it.
                wait_until(|| holder_exited(pid));
            }
            if matches!(scenario.as_str(), "orphan" | "lease_cancel") {
                wait_until(|| runtime.join("stop").exists());
                return;
            }
            thread::sleep(Duration::from_millis(30));
            let request: Value = serde_json::from_slice(&fs::read(&operand).unwrap()).unwrap();
            assert_eq!(request["seed"], "000000000000002a");
            assert_eq!(request["request_revision"], 1);
            let first = !runtime.join("resident").exists();
            if scenario.starts_with("qwen_") {
                assert_eq!(request["model"], QWEN_MODEL);
                assert_eq!(request["revision"], QWEN_REVISION);
                assert_eq!(
                    request["parameters"],
                    json!({
                        "steps":8, "precision":"bf16", "scheduler":"qwen_image_euler"
                    })
                );
                fs::write(runtime.join("resident"), b"verified handle").unwrap();
            } else if scenario.starts_with("flux3_") {
                assert_eq!(request["model"], FLUX3_MODEL);
                assert_eq!(request["revision"], FLUX3_REVISION);
                assert_eq!(
                    request["parameters"],
                    json!({
                        "steps": 16, "precision": "bf16", "scheduler": "flux3_flow_map",
                    })
                );
                fs::write(runtime.join("resident"), b"verified handle").unwrap();
            } else if scenario.starts_with("study_switch") {
                let resident = runtime.join("resident");
                if request["model"] == Z_MODEL {
                    assert_eq!(request["revision"], Z_REVISION);
                    assert_eq!(request["parameters"]["scheduler"], "fixture_z_euler");
                    assert_eq!(request["parameters"]["guidance"], 0.0);
                    assert_eq!(request["parameters"]["steps"], 9);
                    fs::write(resident, "z-image").unwrap();
                } else {
                    assert_eq!(request["model"], MODEL);
                    assert_eq!(request["parameters"]["guidance"], 1.0);
                    let loaded = fs::read_to_string(&resident).unwrap_or_default();
                    fs::write(resident, format!("{loaded} klein")).unwrap();
                }
            } else {
                assert_eq!(request["parameters"]["guidance"], 1.0);
                if scenario != "lost_residency" {
                    fs::write(runtime.join("resident"), b"loaded").unwrap();
                }
            }
            if matches!(scenario.as_str(), "flux3_variable" | "v05_variable_image") {
                fs::write(
                    runtime.join("first-image"),
                    if first { "yes" } else { "no" },
                )
                .unwrap();
            }
            let path = data.join("objects/image-fixture.png");
            fs::write(
                path,
                if matches!(scenario.as_str(), "tamper" | "lease_tamper") {
                    b"corrupt"
                } else {
                    fixture_png(&scenario, first).0
                },
            )
            .unwrap();
            let mut terminal = result(request, &daemon, &scenario, first);
            if scenario.ends_with("v07") {
                let settings = &mut terminal["outcome"]["effective_settings"];
                settings["hardware_path"] = json!("apple_metal_mpsgraph");
                settings["optimizations"] = json!({"accelerated_fp32_products": true});
            }
            if matches!(scenario.as_str(), "study_switch_v05" | "study_switch_v06") {
                assert_eq!(env::var("FIXTURE_OPTION").unwrap(), "--json");
                assert_eq!(terminal["outcome"]["effective_settings"]["steps"], 9);
                let evaluations = if minor == 6 { 8 } else { 9 };
                let measurements = terminal["outcome"]["measurements"].as_array_mut().unwrap();
                for step in 1..=evaluations {
                    measurements.push(json!({
                        "metric": "stage_duration_ns", "unit": "nanoseconds",
                        "stage": format!("denoising_step_{step:02}"), "source": "resut_pipeline",
                        "observation": {"availability": "measured", "value": step * 10,
                            "method": {"aggregation": "duration", "clock": "host_monotonic"}},
                    }));
                    // Track the stand-in's progress separately. Machine stdout in
                    // --json mode carries only the terminal result.
                    let mut progress = example("job-event", "progress-steps");
                    progress["event"]["progress"]["total"] = json!(evaluations);
                    progress["event"]["progress"]["completed"] = json!(step);
                    progress["sequence"] = json!(step);
                    writeln!(log, "denoise {progress}").unwrap();
                }
            }
            terminal
        }
        "artifact" if subcommand == "inspect" => {
            assert_eq!(operand, "image-fixture");
            let first = matches!(scenario.as_str(), "flux3_variable" | "v05_variable_image")
                && fs::read_to_string(runtime.join("first-image")).unwrap() == "yes";
            ipc(json!({"kind": "artifact", "artifact": artifact(&scenario, first)}))
        }
        "stop" => {
            if let Ok(pid) = fs::read_to_string(runtime.join("holder-pid")) {
                // SAFETY: signal zero checks existence and sends no signal.
                assert_eq!(unsafe { libc::kill(pid.parse().unwrap(), 0) }, -1);
                assert_eq!(
                    std::io::Error::last_os_error().raw_os_error(),
                    Some(libc::ESRCH)
                );
                writeln!(log, "holder reaped").unwrap();
            }
            let refuses_stop = if probe {
                scenario == "probe_cannot_stop"
            } else {
                scenario == "escaped"
            };
            if !refuses_stop {
                fs::write(runtime.join("stop"), b"stop").unwrap();
                wait_until(|| !daemon_present(&runtime));
                if probe {
                    let mut starts = fs::OpenOptions::new()
                        .append(true)
                        .open(root.join("starts"))
                        .unwrap();
                    writeln!(starts, "probe stop {index}").unwrap();
                }
            }
            if !probe && scenario == "mutate_v07" {
                fs::write(
                    daemon
                        .with_file_name("Resut_ResutMetal.bundle")
                        .join("Resources/payload"),
                    "changed kernel",
                )
                .unwrap();
            }
            if !probe && scenario == "mutate" {
                fs::OpenOptions::new()
                    .append(true)
                    .open(&daemon)
                    .unwrap()
                    .write_all(b"changed after run")
                    .unwrap();
            }
            daemon_status("stopped", &exe)
        }
        _ => panic!("unexpected fixture command {action} {subcommand}"),
    };
    output(value);
}

#[test]
#[ignore = "stand-in resutd process, invoked by the fixture CLI"]
fn fixture_daemon() {
    let runtime = required_path("RESUT_RUNTIME_ROOT");
    assert!(runtime.starts_with(required_path("FIXTURE_ROOT")));
    let mut pid_file = runtime.join("pid");
    if let Ok(slot) = env::var("FIXTURE_DETACHED_SLOT") {
        // SAFETY: getppid is a read-only query on this fixture process.
        wait_until(|| unsafe { libc::getppid() } == 1);
        if slot == "2" {
            pid_file = runtime.join("pid-2");
        }
    }
    fs::write(&pid_file, process::id().to_string()).unwrap();
    // A daemon spans multiple phases, including cache verification (up to 120 s).
    wait_for_state(Duration::from_secs(180), || runtime.join("stop").exists());
    fs::remove_file(pid_file).unwrap();
}

#[test]
#[ignore = "fixture parent that exits so its daemon children reparent before CLI readiness"]
fn fixture_detached_launcher() {
    let daemon = required_path("FIXTURE_DAEMON_PATH");
    let count = env::var("FIXTURE_DETACHED_COUNT")
        .unwrap()
        .parse::<u32>()
        .unwrap();
    for slot in 1..=count {
        let mut child = daemon_command(&daemon)
            .env("FIXTURE_DETACHED_SLOT", slot.to_string())
            .spawn()
            .unwrap();
        assert!(child.try_wait().unwrap().is_none());
    }
    process::exit(0);
}
