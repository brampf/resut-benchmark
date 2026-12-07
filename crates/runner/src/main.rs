use std::process::ExitCode;

fn main() -> ExitCode {
    match std::env::current_exe() {
        Ok(executable) => ExitCode::from(resut_bench::cli::main_entry(
            std::env::args_os().skip(1),
            executable
                .parent()
                .expect("executable has a parent directory"),
        )),
        Err(error) => {
            eprintln!("resut-bench: {error}");
            ExitCode::FAILURE
        }
    }
}
