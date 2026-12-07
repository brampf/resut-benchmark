use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env,
    fs::{self, File},
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    process::{self, Command, Stdio},
    thread,
    time::Duration,
};

const OUTPUT: &[u8] = b"resut benchmark mock\n";

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Scenario {
    fault: Option<Injection>,
    missing_capability: bool,
    slow_start_ms: u64,
    build_id: Option<String>,
    speed_factor: Option<f64>,
    memory_factor: Option<f64>,
    memory_growth_kib: usize,
    stderr: String,
    tree: bool,
    ready_file: Option<PathBuf>,
    effective_overrides: BTreeMap<String, Value>,
    hang_seed: Option<u64>,
    hang_once_marker: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Injection {
    phase: String,
    kind: Fault,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Fault {
    Hang,
    Crash,
    Nonzero,
    Malformed,
    Missing,
    Extra,
    MissingFile,
    MalformedFile,
}

struct Mock {
    output: PathBuf,
    mode: String,
    scenario: Scenario,
    requested: Option<BTreeMap<String, Value>>,
}

impl Mock {
    fn phase(&self, phase: &str, stdout: &mut impl Write) -> io::Result<()> {
        if !self.scenario.stderr.is_empty() {
            eprintln!("{}", self.scenario.stderr);
        }
        let fault = self
            .scenario
            .fault
            .as_ref()
            .filter(|fault| fault.phase == phase)
            .map(|fault| fault.kind);
        if matches!(fault, Some(Fault::Hang)) && self.should_hang()? {
            self.hang()?;
        }
        match fault {
            Some(Fault::Crash) => {
                // SAFETY: raise sends SIGKILL to this mock process only.
                unsafe { libc::raise(libc::SIGKILL) };
                unreachable!("SIGKILL cannot be handled");
            }
            Some(Fault::Nonzero) => process::exit(7),
            Some(Fault::Malformed) => {
                stdout.write_all(b"{invalid}\n")?;
                return stdout.flush();
            }
            Some(Fault::Missing) => process::exit(0),
            _ => {}
        }
        let reply = match phase {
            "discover" => json!({
                "phase": phase,
                "build_id": self.scenario.build_id.as_deref().unwrap_or("mock-dev"),
                "mode": self.mode,
            }),
            "capabilities" => {
                json!({"phase": phase, "generate": !self.scenario.missing_capability})
            }
            "start" => {
                self.delay_start();
                json!({"phase": phase})
            }
            "generate" => self.generate(fault)?,
            "preflight" | "load" | "warmup" | "collect" | "unload" | "stop"
            | "verify_termination" => {
                json!({"phase": phase})
            }
            _ => return Err(io::Error::other("unknown phase")),
        };
        let mut frame = serde_json::to_vec(&reply)?;
        frame.push(b'\n');
        if matches!(fault, Some(Fault::Extra)) {
            frame.extend_from_slice(b"{}\n");
        }
        stdout.write_all(&frame)?;
        stdout.flush()
    }

    fn delay_start(&self) {
        let speed = self.scenario.speed_factor.unwrap_or(1.0);
        let millis = (self.scenario.slow_start_ms as f64 / speed).min(60_000.0);
        thread::sleep(Duration::from_secs_f64(millis / 1000.0));
    }

    fn generate(&self, fault: Option<Fault>) -> io::Result<Value> {
        if self.mode == "per_invocation" {
            self.delay_start();
        }
        let size = (self.scenario.memory_growth_kib as f64
            * self.scenario.memory_factor.unwrap_or(1.0))
        .min(64.0 * 1024.0) as usize
            * 1024;
        let mut memory = vec![0_u8; size];
        for page in memory.chunks_mut(4096) {
            page[0] = 1;
        }
        let speed = self.scenario.speed_factor.unwrap_or(1.0);
        thread::sleep(Duration::from_secs_f64((0.002 / speed).min(60.0)));
        std::hint::black_box(memory);
        let path = self.output.join("generated.txt");
        match fault {
            Some(Fault::MissingFile) => {}
            Some(Fault::MalformedFile) => fs::write(path, b"wrong bytes")?,
            _ => fs::write(path, OUTPUT)?,
        }
        let mut reply = json!({"phase": "generate", "bytes": OUTPUT.len()});
        if let Some(mut effective) = self.requested.clone() {
            effective.extend(self.scenario.effective_overrides.clone());
            reply["effective"] = json!(effective);
        }
        Ok(reply)
    }

    fn should_hang(&self) -> io::Result<bool> {
        if let Some(seed) = self.scenario.hang_seed
            && self
                .requested
                .as_ref()
                .and_then(|settings| settings.get("seed"))
                .and_then(Value::as_u64)
                != Some(seed)
        {
            return Ok(false);
        }
        if let Some(marker) = &self.scenario.hang_once_marker {
            match File::create_new(marker) {
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
                Err(error) => return Err(error),
            }
        }
        Ok(true)
    }

    fn hang(&self) -> io::Result<()> {
        if self.scenario.tree {
            let mut child = Command::new(env::current_exe()?)
                .arg("tree-child")
                .arg(
                    self.scenario
                        .ready_file
                        .as_deref()
                        .unwrap_or(&self.output.join("tree.json")),
                )
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            child.wait()?;
        } else {
            if let Some(ready) = &self.scenario.ready_file {
                fs::write(ready, b"ready")?;
            }
            thread::sleep(Duration::from_secs(8));
        }
        Ok(())
    }
}

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let action = args
        .next()
        .ok_or_else(|| io::Error::other("missing action"))?;
    if action == "tree-leaf" {
        ignore_term();
        if let Some(ready) = args.next() {
            File::create(ready)?;
        }
        thread::sleep(Duration::from_secs(8));
        return Ok(());
    }
    if action == "tree-child" {
        ignore_term();
        let path = PathBuf::from(
            args.next()
                .ok_or_else(|| io::Error::other("missing readiness file"))?,
        );
        let leaf_ready = path.with_extension("leaf-ready");
        let mut leaf = Command::new(env::current_exe()?)
            .arg("tree-leaf")
            .arg(&leaf_ready)
            .spawn()?;
        while !leaf_ready.try_exists()? {
            if leaf.try_wait()?.is_some() {
                return Err(io::Error::other("mock grandchild exited before readiness"));
            }
            thread::sleep(Duration::from_millis(2));
        }
        // Test observation only. The adapter never opens these files.
        // SAFETY: getppid retrieves this process's parent PID.
        let root = unsafe { libc::getppid() };
        let temporary = path.with_extension("partial");
        fs::write(
            &temporary,
            serde_json::to_vec(&[root as u32, process::id(), leaf.id()])?,
        )?;
        fs::rename(temporary, path)?;
        leaf.wait()?;
        return Ok(());
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Request {
        phase: String,
        output: PathBuf,
        requested: BTreeMap<String, Value>,
    }
    let mut output = None;
    let mut requested = None;
    let mut mode = None;
    let mut scenario = Scenario::default();
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .ok_or_else(|| io::Error::other("missing option value"))?;
        match flag.to_str() {
            Some("--output") => output = Some(PathBuf::from(value)),
            Some("--mode") => mode = value.into_string().ok(),
            Some("--requested") => {
                requested = Some(serde_json::from_slice(value.as_encoded_bytes())?)
            }
            Some("--scenario") => scenario = serde_json::from_slice(&fs::read(Path::new(&value))?)?,
            _ => return Err(io::Error::other("unknown option")),
        }
    }
    if scenario
        .speed_factor
        .is_some_and(|speed| !speed.is_finite() || speed <= 0.0)
        || scenario
            .memory_factor
            .is_some_and(|memory| !memory.is_finite() || memory < 0.0)
    {
        return Err(io::Error::other("invalid mock factors"));
    }
    let mut mock = Mock {
        output: output.ok_or_else(|| io::Error::other("missing output directory"))?,
        mode: mode.ok_or_else(|| io::Error::other("missing mode"))?,
        scenario,
        requested,
    };
    let mut stdout = io::stdout().lock();
    if action == "resident" {
        for phase in io::stdin().lock().lines() {
            let phase = phase?;
            if phase.starts_with('{') {
                let request: Request = serde_json::from_str(&phase)?;
                if request.phase != "generate" {
                    return Err(io::Error::other("expected a generate request"));
                }
                let previous = std::mem::replace(&mut mock.output, request.output);
                mock.requested = Some(request.requested);
                mock.phase(&request.phase, &mut stdout)?;
                mock.output = previous;
                mock.requested = None;
            } else {
                mock.phase(&phase, &mut stdout)?;
            }
            if phase == "stop" {
                break;
            }
        }
    } else {
        mock.phase(
            action
                .to_str()
                .ok_or_else(|| io::Error::other("invalid action"))?,
            &mut stdout,
        )?;
    }
    Ok(())
}

fn ignore_term() {
    // SAFETY: SIG_IGN sets the mock process's disposition for SIGTERM.
    unsafe { libc::signal(libc::SIGTERM, libc::SIG_IGN) };
}
