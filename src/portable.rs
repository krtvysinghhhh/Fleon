use super::Output;
use std::{env, fs, io::Write, path::Path, process::Command};

// The frontend supplies the static program's stdout as values. Emit bytes
// rather than quoted source so every supported string remains literal data.
fn payload(program: Vec<Output>) -> Vec<u8> {
    let mut bytes = Vec::new();
    for value in program {
        match value {
            Output::Text(s) => bytes.extend_from_slice(s.as_bytes()),
            Output::Number(n) => write!(bytes, "{n}").unwrap(),
            Output::Bool(b) => write!(bytes, "{b}").unwrap(),
        }
        bytes.push(b'\n');
    }
    bytes
}

#[cfg(target_os = "linux")]
fn source(bytes: &[u8]) -> Result<String, String> {
    use std::fmt::Write;
    let mut text = String::from(".text\n.globl main\n.type main, %function\nmain:\n");
    match env::consts::ARCH {
        "x86_64" => {
            text.push_str("subq $8, %rsp\nleaq .Lbytes(%rip), %rdi\nmovl $1, %esi\n");
            writeln!(text, "movabsq ${}, %rdx", bytes.len()).unwrap();
            text.push_str("movq stdout@GOTPCREL(%rip), %rcx\nmovq (%rcx), %rcx\ncall fwrite@PLT\n");
            writeln!(text, "movabsq ${}, %rdx", bytes.len()).unwrap();
            text.push_str("cmpq %rdx, %rax\njne .Lerror\nxorl %edi, %edi\ncall fflush@PLT\ntestl %eax, %eax\njne .Lerror\nxorl %eax, %eax\njmp .Ldone\n.Lerror:\nmovl $1, %eax\n.Ldone:\naddq $8, %rsp\nret\n");
        }
        "aarch64" => {
            text.push_str("stp x29, x30, [sp, #-16]!\nmov x29, sp\nadrp x0, .Lbytes\nadd x0, x0, :lo12:.Lbytes\nmov x1, #1\nldr x2, .Lsize\nadrp x3, :got:stdout\nldr x3, [x3, :got_lo12:stdout]\nldr x3, [x3]\nbl fwrite\nldr x1, .Lsize\ncmp x0, x1\nb.ne .Lerror\nmov x0, #0\nbl fflush\ncmp w0, #0\ncset w0, ne\nb .Ldone\n.Lerror:\nmov w0, #1\n.Ldone:\nldp x29, x30, [sp], #16\nret\n.balign 8\n");
            writeln!(text, ".Lsize: .xword {}", bytes.len()).unwrap();
        }
        arch => return Err(format!("unsupported native Linux CPU: {arch}")),
    }
    text.push_str(".section .rodata\n.Lbytes:\n");
    for chunk in bytes.chunks(32) {
        text.push_str(".byte ");
        for (i, b) in chunk.iter().enumerate() {
            if i > 0 {
                text.push(',');
            }
            write!(text, "{b}").unwrap();
        }
        text.push('\n');
    }
    text.push_str(".section .note.GNU-stack,\"\",%progbits\n");
    Ok(text)
}

#[cfg(target_os = "windows")]
fn source(bytes: &[u8]) -> Result<String, String> {
    use std::fmt::Write;
    if env::consts::ARCH != "x86_64" {
        return Err(format!(
            "unsupported native Windows CPU: {}",
            env::consts::ARCH
        ));
    }
    let mut text = String::from(
        "#include <stdio.h>\n#include <io.h>\n#include <fcntl.h>\nstatic const unsigned char data[] = {",
    );
    for chunk in bytes.chunks(32) {
        for b in chunk {
            write!(text, "{b},").unwrap();
        }
        text.push('\n');
    }
    text.push_str("0};\nint main(void) {\n  if (_setmode(_fileno(stdout), _O_BINARY) == -1) return 1;\n  size_t n = sizeof(data)-1;\n  return fwrite(data, 1, n, stdout) != n || fflush(stdout) != 0;\n}\n");
    Ok(text)
}

pub(super) fn compile(program: Vec<Output>, output: &Path) -> Result<(), String> {
    let text = source(&payload(program))?;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let stage = parent.join(format!(".fleon-native-{}", std::process::id()));
    fs::create_dir(&stage).map_err(|e| format!("cannot stage native output: {e}"))?;
    let result = (|| {
        let compiler =
            env::var_os("CC").unwrap_or_else(|| if cfg!(windows) { "clang" } else { "cc" }.into());
        let input = stage.join(if cfg!(windows) {
            "program.c"
        } else {
            "program.s"
        });
        let binary = stage.join(if cfg!(windows) {
            "program.exe"
        } else {
            "program"
        });
        fs::write(&input, text).map_err(|e| e.to_string())?;
        let linked = Command::new(&compiler)
            .arg(input)
            .arg("-o")
            .arg(&binary)
            .output()
            .map_err(|e| format!("cannot run {compiler:?}: {e}"))?;
        if !linked.status.success() {
            return Err(format!(
                "native link failed: {}",
                String::from_utf8_lossy(&linked.stderr)
            ));
        }
        fs::rename(binary, output).map_err(|e| format!("cannot install executable: {e}"))
    })();
    let _ = fs::remove_dir_all(stage);
    result
}
