use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct SourceMap {
    pub source: String,
    paths: Vec<PathBuf>,
    // Flattened byte offset, source file index and one-based line and column.
    lines: Vec<(usize, usize, usize, usize)>,
}

impl SourceMap {
    pub fn location(&self, at: usize) -> Option<(&Path, usize, usize)> {
        let n = self.lines.partition_point(|&(start, ..)| start <= at);
        let &(start, file, line, column) = self.lines.get(n.checked_sub(1)?)?;
        let prefix = self.source.get(start..at)?;
        Some((&self.paths[file], line, column + prefix.chars().count()))
    }

    pub fn diagnostic(&self, message: String) -> String {
        if let Some((offset, detail)) = message
            .strip_prefix("at byte ")
            .and_then(|s| s.split_once(": "))
            && let Some((path, line, column)) = offset.parse().ok().and_then(|at| self.location(at))
        {
            return format!("{}:{line}:{column}: {detail}", path.display());
        }
        message
    }
}

pub fn mapped(path: &Path) -> Result<SourceMap, String> {
    let mut out = SourceMap::default();
    visit(path, &mut Vec::new(), &mut HashSet::new(), &mut out)?;
    Ok(out)
}

fn visit(
    path: &Path,
    stack: &mut Vec<PathBuf>,
    seen: &mut HashSet<PathBuf>,
    out: &mut SourceMap,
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
    let file = out.paths.len();
    out.paths.push(path.clone());
    let mut body = Vec::new();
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
            body.push((i + 1, line));
        }
    }
    let start = out.source.len();
    for (line, text) in body {
        out.lines.push((out.source.len(), file, line, 1));
        out.source.push_str(text);
        out.source.push('\n');
    }
    let eof = out.source.len();
    let eof_line = source.bytes().filter(|&b| b == b'\n').count() + 1;
    let eof_column = source.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    out.lines.push((eof, file, eof_line, eof_column));
    if module {
        let tokens = super::lex(&out.source[start..]).map_err(|msg| {
            if let Some((at, detail)) = msg
                .strip_prefix("at byte ")
                .and_then(|s| s.split_once(": "))
                && let Ok(offset) = at.parse::<usize>()
            {
                return out.diagnostic(super::error(start + offset, detail));
            }
            msg
        })?;
        if let Some(token) = tokens.iter().find(|token| token.kind == super::Kind::Main) {
            return Err(out.diagnostic(super::error(
                start + token.at,
                "imported module cannot declare main",
            )));
        }
    }
    stack.pop();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!(
                "fleon-map-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
        fn write(&self, name: &str, text: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::write(&path, text).unwrap();
            path
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn nested_imports_keep_unicode_columns_crlf_and_exact_eof() {
        let f = Fixture::new();
        let main = f.write("main.fl", "import \"one.fl\"\r\nfn main() {}");
        f.write("one.fl", "import \"two.fl\"\n\nfn one() { return two() }\n");
        f.write(
            "two.fl",
            "// imported twice\nfn two() -> Text { return \"éあ\" }",
        );
        let map = mapped(&main).unwrap();
        for (needle, file, line, column) in [
            ("é", "two.fl", 2, 28),
            ("あ", "two.fl", 2, 29),
            ("fn one", "one.fl", 3, 1),
            ("fn main", "main.fl", 2, 1),
        ] {
            let (path, l, c) = map.location(map.source.find(needle).unwrap()).unwrap();
            assert_eq!(
                (path.file_name().unwrap().to_str().unwrap(), l, c),
                (file, line, column)
            );
        }
        let (_, line, column) = map.location(map.source.len()).unwrap();
        assert_eq!((line, column), (2, 13));
    }
    #[test]
    fn lexer_errors_in_imported_files_point_to_original_line() {
        let f = Fixture::new();
        let main = f.write("main.fl", "import \"one.fl\"\nfn main() {}\n");
        f.write("one.fl", "import \"two.fl\"\n// comment\nfn f() { @ }\n");
        f.write("two.fl", "fn two() { return 2 }\n");
        let msg = mapped(&main).err().unwrap();
        assert!(msg.contains("one.fl:3:10: unexpected character"), "{msg}");
    }
}
