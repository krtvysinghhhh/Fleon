use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

pub fn load(path: &Path) -> Result<String, String> {
    let mut out = String::new();
    visit(path, &mut Vec::new(), &mut HashSet::new(), &mut out)?;
    Ok(out)
}

fn visit(
    path: &Path,
    stack: &mut Vec<PathBuf>,
    seen: &mut HashSet<PathBuf>,
    out: &mut String,
) -> Result<(), String> {
    let path = path
        .canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if stack.contains(&path) {
        return Err(format!("circular import: {}", path.display()));
    }
    if !seen.insert(path.clone()) {
        return Ok(());
    }
    let module = !stack.is_empty();
    stack.push(path.clone());
    let source = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut body = String::new();
    let mut declarations = false;
    for (i, line) in source.lines().enumerate() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("import ") {
            let name = rest
                .trim()
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .filter(|s| !s.contains('"') && Path::new(s).is_relative() && s.ends_with(".fl"))
                .ok_or_else(|| {
                    format!(
                        "{}:{}: expected quoted relative .fl path",
                        path.display(),
                        i + 1
                    )
                })?;
            if declarations {
                return Err(format!(
                    "{}:{}: imports must precede declarations",
                    path.display(),
                    i + 1
                ));
            }
            visit(&path.with_file_name(name), stack, seen, out)?;
        } else {
            declarations |= !trimmed.is_empty() && !trimmed.starts_with("//");
            body.push_str(line);
            body.push('\n');
        }
    }
    if module
        && super::lex(&body)?
            .iter()
            .any(|t| t.kind == super::Kind::Main)
    {
        return Err(format!(
            "{}: imported module cannot declare main",
            path.display()
        ));
    }
    out.push_str(&body);
    stack.pop();
    Ok(())
}
