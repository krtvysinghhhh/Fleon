use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

struct Stage(PathBuf);
impl Stage {
    fn new(parent: &Path) -> Result<Self, String> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        loop {
            let path = parent.join(format!(
                ".fleon-build-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("cannot stage build: {e}")),
            }
        }
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn invoke(command: &mut Command) -> Result<(), String> {
    let result = command
        .output()
        .map_err(|e| format!("cannot run {:?}: {e}", command.get_program()))?;
    if result.status.success() {
        Ok(())
    } else {
        Err(format!(
            "toolchain failed: {}",
            String::from_utf8_lossy(&result.stderr)
        ))
    }
}

pub fn native(c: String, output: &Path, debug: bool) -> Result<(), String> {
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let stage = Stage::new(parent)?;
    let source = stage.0.join("program.c");
    let io = stage.0.join("io.c");
    let binary = stage.0.join(if cfg!(windows) {
        "program.exe"
    } else {
        "program"
    });
    fs::write(&source, c)
        .and_then(|_| fs::write(&io, include_bytes!("io.c")))
        .map_err(|e| e.to_string())?;
    let compiler = env::var_os("CC").unwrap_or_else(|| "clang".into());
    if debug {
        let program_object = stage.0.join("program.o");
        let io_object = stage.0.join("io.o");
        invoke(
            Command::new(&compiler)
                .args(["-O0", "-g", "-gdwarf-4", "-c"])
                .arg(&source)
                .arg("-o")
                .arg(&program_object),
        )?;
        invoke(
            Command::new(&compiler)
                .args(["-O0", "-g", "-gdwarf-4", "-c"])
                .arg(&io)
                .arg("-o")
                .arg(&io_object),
        )?;
        invoke(
            Command::new(&compiler)
                .arg(&program_object)
                .arg(&io_object)
                .arg("-o")
                .arg(&binary),
        )?;
    } else {
        let mut command = Command::new(&compiler);
        if env::var_os("FLEON_SANITIZE").is_some() && !cfg!(windows) {
            command.args([
                "-O1",
                "-g",
                "-fsanitize=address,undefined",
                "-fno-omit-frame-pointer",
            ]);
        } else {
            command.arg("-O2");
        }
        invoke(command.arg(&source).arg(&io).arg("-o").arg(&binary))?;
    }
    if debug && cfg!(target_os = "macos") {
        let symbols = output.with_extension(format!(
            "{}dSYM",
            output
                .extension()
                .and_then(|value| value.to_str())
                .map(|value| format!("{value}."))
                .unwrap_or_default()
        ));
        invoke(Command::new("dsymutil").arg(&binary).arg("-o").arg(symbols))?;
    }
    fs::rename(&binary, output).map_err(|e| format!("cannot install output: {e}"))?;
    Ok(())
}

fn wasm_ld() -> PathBuf {
    if let Some(path) = env::var_os("WASM_LD") {
        return path.into();
    }
    if let Ok(r) = Command::new("rustup")
        .args(["run", "stable", "rustc", "--print", "target-libdir"])
        .output()
        && r.status.success()
        && let Some(parent) = Path::new(String::from_utf8_lossy(&r.stdout).trim()).parent()
    {
        let path = parent.join("bin/gcc-ld").join(if cfg!(windows) {
            "wasm-ld.exe"
        } else {
            "wasm-ld"
        });
        if path.is_file() {
            return path;
        }
    }
    "wasm-ld".into()
}

pub fn wasm(c: String) -> Result<Vec<u8>, String> {
    let stage = Stage::new(&env::temp_dir())?;
    let source = stage.0.join("program.c");
    let object = stage.0.join("program.o");
    let binary = stage.0.join("program.wasm");
    fs::write(&source, c).map_err(|e| e.to_string())?;
    invoke(
        Command::new(env::var_os("WASM_CC").unwrap_or_else(|| "clang".into()))
            .args([
                "--target=wasm32",
                "-DFLEON_WASM",
                "-ffreestanding",
                "-O2",
                "-c",
            ])
            .arg(source)
            .arg("-o")
            .arg(&object),
    )?;
    invoke(
        Command::new(wasm_ld())
            .args([
                "--no-entry",
                "--export=fleon_main",
                "--export-memory",
                "--export=__heap_base",
                "--allow-undefined",
            ])
            .arg(object)
            .arg("-o")
            .arg(&binary),
    )?;
    fs::read(binary).map_err(|e| e.to_string())
}
