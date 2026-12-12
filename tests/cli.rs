use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

fn example_grant_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn z200c() -> Command {
    Command::new(env!("CARGO_BIN_EXE_z200c"))
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "{prefix}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("src")).unwrap();
        Self { path }
    }

    fn join(&self, path: impl AsRef<Path>) -> PathBuf {
        self.path.join(path)
    }
}

impl AsRef<Path> for TempDir {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<std::ffi::OsStr> for TempDir {
    fn as_ref(&self) -> &std::ffi::OsStr {
        self.path.as_os_str()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

struct Package {
    dir: TempDir,
    name: String,
}

impl Package {
    fn new(prefix: &str, name: &str, source: &str) -> Self {
        let dir = TempDir::new(prefix);
        std::fs::write(
            dir.join("Chill.toml"),
            format!("[package]\nname = \"{name}\"\n\n[build]\nentry = \"src/main.ch\"\n"),
        )
        .unwrap();
        std::fs::write(dir.join("src/main.ch"), source).unwrap();
        Self {
            dir,
            name: name.to_owned(),
        }
    }

    fn compile(&self) -> Output {
        z200c().arg("compile").arg(&self.dir).output().unwrap()
    }

    fn compile_backend(&self, backend: &str) -> Output {
        z200c()
            .arg("compile")
            .arg("--backend")
            .arg(backend)
            .arg(&self.dir)
            .output()
            .unwrap()
    }

    fn compile_llvm(&self) -> Output {
        z200c()
            .arg("compile")
            .arg("--llvm")
            .arg(&self.dir)
            .output()
            .unwrap()
    }

    fn compile_llvm_with_env(&self, key: &str, value: &str) -> Output {
        z200c()
            .arg("compile")
            .arg("--llvm")
            .arg(&self.dir)
            .env(key, value)
            .output()
            .unwrap()
    }

    fn binary(&self) -> PathBuf {
        self.dir.join(format!("target/z200c/{}-llvm", self.name))
    }

    fn run(&self) -> Output {
        Command::new(self.binary()).output().unwrap()
    }

    fn run_default(&self) -> Output {
        Command::new(self.dir.join(format!("target/z200c/{}", self.name)))
            .output()
            .unwrap()
    }

    fn run_with_env(&self, key: &str, value: &str) -> Output {
        Command::new(self.binary())
            .env(key, value)
            .output()
            .unwrap()
    }
}

fn assert_success(output: &Output) {
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn example(name: &str) -> String {
    format!("{}/examples/{}", env!("CARGO_MANIFEST_DIR"), name)
}

#[test]
fn check_hello_succeeds() {
    let output = z200c().arg("check").arg(example("hello")).output().unwrap();

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("checked hello"));
}

#[test]
fn run_hello_prints_greeting() {
    let output = z200c().arg("run").arg(example("hello")).output().unwrap();

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, b"Hello, world!\n");
    assert!(output.stderr.is_empty());
}

#[test]
fn run_text_output_matches_golden() {
    let directory = TempDir::new("z200c-golden");
    std::fs::write(
        directory.join("Chill.toml"),
        r#"
[package]
name = "golden"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        directory.join("src/main.ch"),
        r#"
M: MODULE
  WRITE("value=");
  WRITELINE("ok");
  WRITELINE();
END M;
"#,
    )
    .unwrap();

    let output = z200c().arg("run").arg(&directory).output().unwrap();

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, b"value=ok\n\n");
    assert!(output.stderr.is_empty());
}

#[test]
fn run_procedures_example_succeeds_without_output() {
    let output = z200c()
        .arg("run")
        .arg(example("procedures"))
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());
}

#[test]
fn run_pipeline_example_succeeds() {
    let output = z200c()
        .arg("run")
        .arg(example("pipeline"))
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());
}

#[test]
fn pipeline_is_stable_under_yield_variations() {
    for interval in ["1", "2", "3", "5", "8", "13"] {
        let output = z200c()
            .env("Z200C_YIELD_INTERVAL", interval)
            .arg("run")
            .arg(example("pipeline"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "yield interval {interval}: stdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stdout.is_empty());
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn process_step_limit_bounds_infinite_process_programs() {
    let dir = TempDir::new("z200c-step-limit");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "step-limit"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL ticks INT := 0;

  Ticker: PROCESS();
    DO FOR EVER;
      ticks := ticks + 1;
    OD;
  END Ticker;

  START Ticker();
END M;
"#,
    )
    .unwrap();

    let output = z200c()
        .env("Z200C_MAX_PROCESS_STEPS", "64")
        .arg("run")
        .arg(&dir)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());

    let reported = z200c()
        .env("Z200C_MAX_PROCESS_STEPS", "64")
        .env("Z200C_STEP_REPORT", "1")
        .arg("run")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(reported.status.success());
    assert!(
        String::from_utf8_lossy(&reported.stderr).contains("step limit reached"),
        "stderr: {}",
        String::from_utf8_lossy(&reported.stderr)
    );
}

#[test]
fn run_modules_example_succeeds() {
    let output = z200c().arg("run").arg(example("modules")).output().unwrap();

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());
}

#[test]
fn run_spec_example_succeeds() {
    let output = z200c().arg("run").arg(example("spec")).output().unwrap();

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());
}

#[test]
fn run_control_example_succeeds() {
    let output = z200c().arg("run").arg(example("control")).output().unwrap();

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());
}

#[test]
fn run_multifile_example_succeeds() {
    let output = z200c()
        .arg("run")
        .arg(example("multifile"))
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn run_showcase_example_succeeds() {
    let output = z200c()
        .arg("run")
        .arg(example("showcase"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());
}

#[test]
fn compiles_native_hello_world() {
    let dir = TempDir::new("z200c-native-hello");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativehello"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
Hello: MODULE
  WRITELINE("Hello, native!");
END Hello;
"#,
    )
    .unwrap();

    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativehello");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "Hello, native!\n");
}

#[test]
fn compiles_native_integer_program() {
    let dir = TempDir::new("z200c-native-int");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativeint"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL x INT INIT := 2;
  DCL y INT INIT := 3;
  DCL z INT;
  z := x + y * 2;
  ASSERT z = 8;
  IF z = 8 THEN
    WRITELINE("native ok");
  ELSE
    WRITELINE("bad");
  FI;
END M;
"#,
    )
    .unwrap();

    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativeint");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "native ok\n");
}

#[test]
fn compiles_native_procedures_example() {
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(example("procedures"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = format!(
        "{}/examples/procedures/target/z200c/procedures",
        env!("CARGO_MANIFEST_DIR")
    );
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert!(run.stdout.is_empty());
}

#[test]
fn compiles_native_array_program() {
    let dir = TempDir::new("z200c-native-array");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativearray"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a ARRAY(1:3) INT;
  a(1) := 4;
  a(2) := 5;
  a(3) := a(1) + a(2);
  ASSERT a(3) = 9;
  WRITELINE("array ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativearray");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "array ok\n");
}

#[test]
fn compiles_native_loop_program() {
    let dir = TempDir::new("z200c-native-loop");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativeloop"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a ARRAY(1:3) INT;
  DCL sum INT INIT := 0;
  DO FOR i := 1 TO 3;
    a(i) := i * 2;
    sum := sum + a(i);
  OD;
  ASSERT sum = 12;
  DO WHILE sum > 10;
    sum := sum - 1;
  OD;
  ASSERT sum = 10;
  WRITELINE("loop ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativeloop");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "loop ok\n");
}

#[test]
fn compiles_native_array_literals() {
    let dir = TempDir::new("z200c-native-arraylit");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativearraylit"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a ARRAY(1:3) INT INIT := [1, 2, 3];
  DCL b ARRAY(1:3) INT;
  b := [4, 5, 6];
  ASSERT a(2) = 2;
  ASSERT b(3) = 6;
  WRITELINE("lit ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativearraylit");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "lit ok\n");
}

#[test]
fn compiles_native_array_copy() {
    let dir = TempDir::new("z200c-native-arraycopy");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativearraycopy"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a ARRAY(1:3) INT INIT := [1, 2, 3];
  DCL b ARRAY(1:3) INT;
  b := a;
  ASSERT b(1) = 1;
  ASSERT b(3) = 3;
  WRITELINE("copy ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativearraycopy");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "copy ok\n");
}

#[test]
fn compiles_native_case_program() {
    let dir = TempDir::new("z200c-native-case");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativecase"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL x INT INIT := 2;
  DCL result INT INIT := 0;
  CASE x OF
    (1): result := 10;
    (2, 3): result := 20;
    (ELSE): result := 30;
  ESAC;
  ASSERT result = 20;
  CASE x OF
    (4): result := 40;
    ELSE
      result := 50;
  ESAC;
  ASSERT result = 50;
  WRITELINE("case ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativecase");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "case ok\n");
}

#[test]
fn compiles_native_multiple_case_selectors() {
    let dir = TempDir::new("z200c-native-case2");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativecase2"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL x INT INIT := 1;
  DCL y INT INIT := 3;
  DCL result INT INIT := 0;
  CASE x, y OF
    (1), (2): result := 12;
    (1), (3): result := 13;
    (ELSE), (ELSE): result := 99;
  ESAC;
  ASSERT result = 13;
  WRITELINE("case2 ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativecase2");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "case2 ok\n");
}

#[test]
fn compiles_native_begin_blocks() {
    let dir = TempDir::new("z200c-native-begin");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativebegin"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL x INT INIT := 1;
  BEGIN
    DCL x INT INIT := 5;
    DCL y INT INIT := x + 2;
    ASSERT y = 7;
    BEGIN
      DCL z ARRAY(1:2) INT INIT := [3, 4];
      ASSERT z(2) = 4;
    END;
  END;
  ASSERT x = 1;
  WRITELINE("begin ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativebegin");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "begin ok\n");
}

#[test]
fn compiles_native_multidimensional_arrays() {
    let dir = TempDir::new("z200c-native-md");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativemd"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a ARRAY(1:2, 1:2) INT INIT := [[1, 2], [3, 4]];
  DCL b ARRAY(1:2, 1:2) INT;
  b := a;
  ASSERT a(2, 1) = 3;
  ASSERT b(1, 2) = 2;
  b(2, 2) := 9;
  ASSERT b(2, 2) = 9;
  WRITELINE("md ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativemd");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "md ok\n");
}

#[test]
fn compiles_native_array_equality() {
    let dir = TempDir::new("z200c-native-arrayeq");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativearrayeq"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a ARRAY(1:3) INT INIT := [1, 2, 3];
  DCL b ARRAY(1:3) INT INIT := [1, 2, 3];
  DCL c ARRAY(1:3) INT INIT := [1, 2, 4];
  ASSERT a = b;
  ASSERT a /= c;
  IF a = b THEN
    WRITELINE("eq ok");
  FI;
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativearrayeq");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "eq ok\n");
}

#[test]
fn compiles_native_string_comparisons() {
    let dir = TempDir::new("z200c-native-str");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativestr"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a CHARS INIT := "alpha";
  DCL b CHARS INIT := "beta";
  ASSERT a = "alpha";
  ASSERT a /= b;
  ASSERT a < b;
  WRITELINE("str ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativestr");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "str ok\n");
}

#[test]
fn compiles_native_string_concatenation() {
    let dir = TempDir::new("z200c-native-concat");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativeconcat"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a CHARS INIT := "foo";
  DCL b CHARS INIT := "bar";
  DCL c CHARS;
  c := a // b;
  ASSERT c = "foobar";
  a //:= "!";
  ASSERT a = "foo!";
  WRITELINE(c);
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativeconcat");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "foobar\n");
}

#[test]
fn compiles_native_out_inout_parameters() {
    let dir = TempDir::new("z200c-native-params");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativeparams"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  Calc: PROC (n INT, doubled INT OUT, total INT INOUT);
    doubled := n * 2;
    total := total + doubled;
  END Calc;

  DCL n INT INIT := 3;
  DCL d INT INIT := 0;
  DCL t INT INIT := 1;
  Calc(n, d, t);
  ASSERT d = 6;
  ASSERT t = 7;
  WRITELINE("params ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativeparams");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "params ok\n");
}

#[test]
fn compiles_native_scalar_references() {
    let dir = TempDir::new("z200c-native-ref");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativeref"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL x INT INIT := 3;
  DCL p REF INT;
  p := ->x;
  ASSERT p-> = 3;
  p-> := 7;
  ASSERT x = 7;
  WRITELINE("ref ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativeref");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "ref ok\n");
}

#[test]
fn compiles_native_null_references() {
    let dir = TempDir::new("z200c-native-null");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativenull"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL x INT INIT := 1;
  DCL p REF INT INIT := NULL;
  DCL q REF INT;
  ASSERT p = NULL;
  p := ->x;
  ASSERT p /= NULL;
  q := NULL;
  ASSERT q = NULL;
  WRITELINE("null ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativenull");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "null ok\n");
}

#[test]
fn compiles_native_array_element_references() {
    let dir = TempDir::new("z200c-native-refarr");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativerefarr"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a ARRAY(1:3) INT INIT := [1, 2, 3];
  DCL p REF INT;
  p := ->a(2);
  ASSERT p-> = 2;
  p-> := 9;
  ASSERT a(2) = 9;
  WRITELINE("refarr ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativerefarr");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "refarr ok\n");
}

#[test]
fn compiles_native_set_modes() {
    let dir = TempDir::new("z200c-native-set");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativeset"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE Color = SET(red, green, blue);
  DCL c Color INIT := red;
  DCL d Color;
  DCL arr ARRAY(1:2) Color;
  ASSERT c = red;
  c := blue;
  ASSERT c /= red;
  d := c;
  ASSERT d = blue;
  arr(1) := green;
  ASSERT arr(1) = green;
  WRITELINE("set ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativeset");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "set ok\n");
}

#[test]
fn compiles_native_readline() {
    let dir = TempDir::new("z200c-native-read");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativeread"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL line CHARS;
  line := READLINE();
  WRITELINE(line);
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativeread");
    let mut child = std::process::Command::new(binary)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"hello\n").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "hello\n");
}

#[test]
fn compiles_native_labelled_exit() {
    let dir = TempDir::new("z200c-native-label");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativelabel"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL i INT INIT := 0;
  DCL j INT INIT := 0;
  DCL found INT INIT := 0;
  Outer: DO FOR a := 1 TO 3;
    DO FOR b := 1 TO 3;
      i := a;
      j := b;
      IF b = 2 THEN
        found := a;
        EXIT Outer;
      FI;
    OD;
  OD;
  ASSERT found = 1;
  ASSERT i = 1;
  ASSERT j = 2;
  WRITELINE("label ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativelabel");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "label ok\n");
}

#[test]
fn compiles_native_structures() {
    let dir = TempDir::new("z200c-native-struct");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativestruct"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE Point = STRUCT (x INT, y INT);
  NEWMODE Line = STRUCT (a Point, b Point);
  DCL p Point;
  DCL q Point;
  DCL l Line;
  p.x := 2;
  p.y := 3;
  q := p;
  ASSERT q.x = 2;
  q.y := 9;
  ASSERT q.y = 9;
  ASSERT p.y = 3;
  l.a := p;
  l.b := q;
  ASSERT l.a.x = 2;
  ASSERT l.b.y = 9;
  WRITELINE("struct ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativestruct");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "struct ok\n");
}

#[test]
fn compiles_native_structure_equality_and_field_references() {
    let dir = TempDir::new("z200c-native-structeq");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativestructeq"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE Point = STRUCT (x INT, y INT);
  DCL p Point;
  DCL q Point;
  DCL r REF INT;
  p.x := 2;
  p.y := 3;
  q := p;
  ASSERT p = q;
  q.y := 9;
  ASSERT p /= q;
  r := ->q.y;
  r-> := 7;
  ASSERT q.y = 7;
  WRITELINE("structeq ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativestructeq");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "structeq ok\n");
}

#[test]
fn native_runtime_checks_fail_cleanly() {
    let cases = [
        (
            "bounds",
            r#"
M: MODULE
  DCL a ARRAY(1:2) INT;
  a(3) := 1;
END M;
"#,
            "RANGEFAIL: array index out of bounds",
        ),
        (
            "divzero",
            r#"
M: MODULE
  DCL x INT INIT := 1;
  DCL y INT INIT := 0;
  x := x / y;
END M;
"#,
            "OVERFLOW: division by zero",
        ),
        (
            "overflow",
            r#"
M: MODULE
  DCL x LONG_INT INIT := 9223372036854775807;
  x := x + 1;
END M;
"#,
            "OVERFLOW: integer overflow",
        ),
        (
            "nullderef",
            r#"
M: MODULE
  DCL p REF INT;
  ASSERT p-> = 1;
END M;
"#,
            "EMPTY: NULL dereference",
        ),
    ];
    for (name, source, expected) in cases {
        let dir = TempDir::new(&format!("z200c-native-{name}"));
        let package = format!("native{name}");
        std::fs::write(
            dir.join("Chill.toml"),
            format!(
                r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
            ),
        )
        .unwrap();
        std::fs::write(dir.join("src/main.ch"), source).unwrap();
        let output = z200c()
            .arg("compile")
            .arg("--backend=c")
            .arg(&dir)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "compile {name}: stdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let binary = dir.join(format!("target/z200c/{package}"));
        let run = std::process::Command::new(binary).output().unwrap();
        assert!(
            !run.status.success(),
            "native run `{name}` unexpectedly succeeded"
        );
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(stderr.contains(expected), "stderr: {stderr}");
    }
}

#[test]
fn compiles_native_arrays_of_structures() {
    let dir = TempDir::new("z200c-native-arrstruct");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativearrstruct"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE Point = STRUCT (x INT, y INT);
  DCL points ARRAY(1:2) Point;
  DCL other ARRAY(1:2) Point;
  points(1).x := 1;
  points(1).y := 2;
  points(2).x := 3;
  points(2).y := 4;
  ASSERT points(2).x = 3;
  other := points;
  ASSERT other(1).y = 2;
  WRITELINE("arrstruct ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativearrstruct");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "arrstruct ok\n");
}

#[test]
fn compiles_native_exceptions_and_handlers() {
    let dir = TempDir::new("z200c-native-exceptions");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativeexc"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a ARRAY(1:2) INT;

  P: PROC (n INT) RETURNS (INT) EXCEPTIONS (fail);
    IF n < 0 THEN
      CAUSE fail;
    FI;
    RETURN n;
  END
  ON (fail):
    RESULT -1;
  END P;

  ASSERT P(-1) = -1;
  ASSERT P(3) = 3;

  BEGIN
    a(3) := 1;
  END
  ON (RANGEFAIL):
    WRITELINE("range caught");
  END;

  BEGIN
    ASSERT FALSE;
  END
  ON (ASSERTFAIL):
    WRITELINE("assert caught");
  END;

  BEGIN
    DCL x LONG_INT INIT := 9223372036854775807;
    x := x + 1;
  END
  ON (OVERFLOW):
    WRITELINE("overflow caught");
  END;

  CAUSE boom;
END
ON (boom):
  WRITELINE("boom caught");
END;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativeexc");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "range caught
assert caught
overflow caught
boom caught
"
    );
}

#[test]
fn native_unhandled_exception_fails_cleanly() {
    let dir = TempDir::new("z200c-native-unhandled");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativeunhandled"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  CAUSE boom;
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativeunhandled");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(!run.status.success());
    assert!(
        String::from_utf8_lossy(&run.stderr).contains("unhandled exception: boom"),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn compiles_native_powersets() {
    let dir = TempDir::new("z200c-native-powersets");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativeps"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE Flags = STRUCT (on POWERSET CHAR, count INT);
  DCL f Flags;
  DCL g Flags;
  DCL base POWERSET CHAR INIT := ['a':'c'];
  DCL extra POWERSET CHAR INIT := ['x'];
  DCL digits POWERSET INT;
  DCL two POWERSET INT INIT := [2];
  DCL middle POWERSET INT INIT := [3:4];
  DCL three POWERSET INT INIT := [3];
  DCL sets ARRAY(1:2) POWERSET INT;
  DCL copy ARRAY(1:2) POWERSET INT;

  F: PROC (left POWERSET CHAR, right POWERSET CHAR) RETURNS (POWERSET CHAR);
    RETURN left + right;
  END F;

  P: PROC (io POWERSET CHAR INOUT);
    io +:= ['z'];
  END P;

  base := ['a':'c'];
  ASSERT 'b' IN base;
  ASSERT NOT ('z' IN base);
  ASSERT base = ['a', 'b', 'c'];

  digits := [1, 3:5];
  ASSERT 3 IN digits;
  ASSERT NOT (2 IN digits);
  ASSERT digits = [1, 3, 4, 5];
  ASSERT digits + two = [1:5];
  ASSERT digits * middle = [3, 4];
  ASSERT digits - three = [1, 4, 5];

  f.on := base;
  f.count := 3;
  g := f;
  ASSERT g.on = ['a':'c'];
  g.on -:= ['b'];
  ASSERT g.on = ['a', 'c'];
  ASSERT f.on = ['a':'c'];

  ASSERT F(base, extra) = ['a':'c', 'x'];
  P(base);
  ASSERT base = ['a':'c', 'z'];
  ASSERT 'z' IN base;

  sets(1) := [1, 3];
  sets(2) := [2:4];
  copy := sets;
  ASSERT sets = copy;
  ASSERT 3 IN sets(1);
  copy(2) := [9];
  ASSERT sets /= copy;

  base := [];
  ASSERT base = [];
  ASSERT NOT ('a' IN base);
  WRITELINE("powerset ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativeps");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "powerset ok
"
    );
}

#[test]
fn native_unordered_powerset_comparison_fails_cleanly() {
    let dir = TempDir::new("z200c-native-powerset-order");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativepsorder"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a POWERSET INT;
  DCL b POWERSET INT;
  a := [1];
  b := [2];
  ASSERT a < b;
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativepsorder");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(!run.status.success());
    assert!(
        String::from_utf8_lossy(&run.stderr).contains("E0500: powersets are not ordered"),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn compiles_native_array_parameters() {
    let dir = TempDir::new("z200c-native-array-params");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativearrparam"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a ARRAY(1:3) INT;
  DCL b ARRAY(1:3) INT;
  DCL m ARRAY(1:2, 1:2) INT;
  DCL n ARRAY(0:1, 2:3) INT;
  NEWMODE Point = STRUCT (x INT, y INT);
  DCL points ARRAY(1:2) Point;

  Sum: PROC (v ARRAY(1:3) INT) RETURNS (INT);
    RETURN v(1) + v(2) + v(3);
  END Sum;

  MutateIn: PROC (v ARRAY(1:3) INT);
    v(1) := 99;
  END MutateIn;

  Fill: PROC (v ARRAY(1:3) INT OUT);
    v(1) := 7;
    v(2) := 8;
    v(3) := 9;
  END Fill;

  Bump: PROC (v ARRAY(1:3) INT INOUT);
    v(1) +:= 10;
    v(2) +:= 10;
    v(3) +:= 10;
  END Bump;

  Alias: PROC (v ARRAY(1:3) INT LOC);
    v(3) := 42;
  END Alias;

  Sum2: PROC (v ARRAY(1:2, 1:2) INT) RETURNS (INT);
    RETURN v(1,1) + v(1,2) + v(2,1) + v(2,2);
  END Sum2;

  Fill2: PROC (v ARRAY(0:1, 2:3) INT OUT);
    v(0,2) := 1;
    v(0,3) := 2;
    v(1,2) := 3;
    v(1,3) := 4;
  END Fill2;

  MovePoint: PROC (p ARRAY(1:2) Point INOUT);
    p(1).x := 5;
    p(2).y := 6;
  END MovePoint;

  a := [1, 2, 3];
  ASSERT Sum(a) = 6;
  MutateIn(a);
  ASSERT a(1) = 1;
  ASSERT a(2) = 2;
  ASSERT a(3) = 3;

  Fill(b);
  ASSERT b(1) = 7;
  ASSERT b(2) = 8;
  ASSERT b(3) = 9;
  Bump(b);
  ASSERT b(1) = 17;
  ASSERT b(2) = 18;
  ASSERT b(3) = 19;
  Alias(b);
  ASSERT b(3) = 42;

  m := [[1,2],[3,4]];
  ASSERT Sum2(m) = 10;
  Fill2(n);
  ASSERT n(0,2) = 1;
  ASSERT n(0,3) = 2;
  ASSERT n(1,2) = 3;
  ASSERT n(1,3) = 4;

  MovePoint(points);
  ASSERT points(1).x = 5;
  ASSERT points(2).y = 6;
  WRITELINE("array params ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativearrparam");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "array params ok
"
    );
}

#[test]
fn compiles_native_array_results() {
    let dir = TempDir::new("z200c-native-array-results");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativearrret"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a ARRAY(1:2) INT;
  DCL b ARRAY(1:2) INT;
  NEWMODE Point = STRUCT (x INT, y INT);
  DCL points ARRAY(1:2) Point;

  Pair: PROC () RETURNS (ARRAY(1:2) INT);
    RETURN [11, 12];
  END Pair;

  Copy: PROC (v ARRAY(1:2) INT) RETURNS (ARRAY(1:2) INT);
    RETURN v;
  END Copy;

  Sum: PROC (v ARRAY(1:2) INT) RETURNS (INT);
    RETURN v(1) + v(2);
  END Sum;

  MakePoints: PROC () RETURNS (ARRAY(1:2) Point);
    DCL temp ARRAY(1:2) Point;
    temp(1).x := 1;
    temp(1).y := 2;
    temp(2).x := 3;
    temp(2).y := 4;
    RETURN temp;
  END MakePoints;

  WithHandler: PROC () RETURNS (ARRAY(1:2) INT) EXCEPTIONS (fail);
    CAUSE fail;
  END
  ON (fail):
    RESULT [7, 8];
  END WithHandler;

  a := Pair();
  ASSERT a(1) = 11;
  ASSERT a(2) = 12;
  ASSERT Sum(a) = 23;
  ASSERT Sum(Pair()) = 23;

  b := Copy(a);
  ASSERT b(1) = 11;
  b(2) := 20;
  ASSERT a(2) = 12;

  a := WithHandler();
  ASSERT a(1) = 7;
  ASSERT a(2) = 8;

  points := MakePoints();
  ASSERT points(1).x = 1;
  ASSERT points(1).y = 2;
  ASSERT points(2).x = 3;
  ASSERT points(2).y = 4;
  WRITELINE("array results ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativearrret");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "array results ok
"
    );
}

#[test]
fn compiles_native_array_literal_arguments() {
    let dir = TempDir::new("z200c-native-array-literal-args");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativearrlit"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  Sum: PROC (v ARRAY(1:2) INT) RETURNS (INT);
    RETURN v(1) + v(2);
  END Sum;

  Sum2: PROC (v ARRAY(1:2, 1:2) INT) RETURNS (INT);
    RETURN v(1,1) + v(1,2) + v(2,1) + v(2,2);
  END Sum2;

  StrSum: PROC (v ARRAY(1:2) CHARS) RETURNS (INT);
    IF v(1) = "a" AND v(2) = "b" THEN
      RETURN 1;
    FI;
    RETURN 0;
  END StrSum;

  ASSERT Sum([9, 10]) = 19;
  ASSERT Sum2([[1,2],[3,4]]) = 10;
  ASSERT StrSum(["a", "b"]) = 1;
  WRITELINE("array literal args ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativearrlit");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "array literal args ok
"
    );
}

#[test]
fn compiles_native_composite_references() {
    let dir = TempDir::new("z200c-native-composite-refs");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativerefcomp"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE P = STRUCT (x INT, y INT);
  DCL p P;
  DCL a ARRAY(1:2) INT;
  DCL grid ARRAY(1:2, 1:2) P;
  DCL r REF INT;
  DCL rp REF P;
  DCL ra REF ARRAY(1:2) INT;
  DCL rg REF ARRAY(1:2, 1:2) P;
  DCL temp P;

  Sum: PROC (v ARRAY(1:2) INT) RETURNS (INT);
    RETURN v(1) + v(2);
  END Sum;

  Fill: PROC (v ARRAY(1:2) INT OUT);
    v(1) := 10;
    v(2) := 20;
  END Fill;

  rp := ->p;
  rp->.x := 8;
  rp->.y := 9;
  ASSERT p.x = 8;
  ASSERT p.y = 9;

  r := ->p.x;
  r-> := 7;
  ASSERT p.x = 7;

  a := [1, 2];
  r := ->a(2);
  r-> := 9;
  ASSERT a(2) = 9;

  rp := ->grid(2, 1);
  rp->.x := 4;
  rp->.y := 5;
  ASSERT grid(2, 1).x = 4;
  ASSERT grid(2, 1).y = 5;

  ra := ->a;
  ASSERT ra->(2) = 9;
  ra->(1) := 7;
  ASSERT a(1) = 7;
  ASSERT Sum(ra->) = 16;
  Fill(ra->);
  ASSERT a(1) = 10;
  ASSERT a(2) = 20;

  rg := ->grid;
  temp := rg->(2, 1);
  ASSERT temp.x = 4;
  temp.x := 6;
  rg->(2, 1) := temp;
  ASSERT grid(2, 1).x = 6;
  WRITELINE("composite refs ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativerefcomp");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "composite refs ok
"
    );
}

#[test]
fn compiles_native_cross_module_grants() {
    let dir = TempDir::new("z200c-native-grants");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativegrants"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
Counter: SPEC MODULE
  GRANT value, Bump;
  DCL value INT;
  Bump: PROC () END;
END Counter;

Counter: MODULE
  DCL value INT INIT := 40;

  Bump: PROC ();
    value := value + 1;
  END Bump;
END Counter;

Driver: MODULE
  SEIZE value, Bump;
  ASSERT value = 40;
  Bump();
  ASSERT value = 41;
  Bump();
  ASSERT value = 42;
  WRITELINE("cross module ok");
END Driver;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativegrants");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "cross module ok
"
    );
}

#[test]
fn compiles_native_seized_modes() {
    let dir = TempDir::new("z200c-native-seized-modes");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativemodes"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
Types: MODULE
  NEWMODE Point = STRUCT (x INT, y INT);
  GRANT Point;
END Types;

Use: MODULE
  SEIZE Point;
  DCL p Point;

  F: PROC (v Point) RETURNS (INT);
    RETURN v.x + v.y;
  END F;

  p.x := 1;
  p.y := 2;
  ASSERT F(p) = 3;
  WRITELINE("seized modes ok");
END Use;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativemodes");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "seized modes ok
"
    );
}

#[test]
fn compiles_native_imported_modes_in_declarations() {
    let dir = TempDir::new("z200c-native-imported-modes");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativeimportedmodes"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
Types: MODULE
  NEWMODE Point = STRUCT (x INT, y INT);
  NEWMODE Color = SET(red, green, blue);
  GRANT Point, Color;
END Types;

Use: MODULE
  SEIZE Point, Color;
  DCL p Point;
  DCL c Color;
  DCL grid ARRAY(1:2) Point;
  NEWMODE Line = STRUCT (a Point, b Point);
  DCL l Line;

  F: PROC (v Point) RETURNS (INT);
    RETURN v.x + v.y;
  END F;

  p.x := 1;
  p.y := 2;
  c := red;
  ASSERT c = red;
  ASSERT c /= blue;
  c := blue;

  grid(1).x := 3;
  grid(2).y := 4;
  l.a := p;
  l.b := grid(1);
  ASSERT F(l.a) = 3;
  ASSERT l.b.x = 3;
  ASSERT grid(2).y = 4;
  WRITELINE("imported modes ok");
END Use;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativeimportedmodes");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "imported modes ok
"
    );
}

#[test]
fn compiles_native_forward_seized_modes() {
    let dir = TempDir::new("z200c-native-forward-modes");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativeforwardmodes"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
Use: MODULE
  SEIZE Point;
  DCL p Point;
  NEWMODE Line = STRUCT (a Point, b Point);
  DCL l Line;
  p.x := 1;
  l.a := p;
  ASSERT l.a.x = 1;
  WRITELINE("forward mode ok");
END Use;

Types: MODULE
  NEWMODE Point = STRUCT (x INT, y INT);
  GRANT Point;
END Types;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativeforwardmodes");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "forward mode ok
"
    );
}

#[test]
fn compiles_native_text_phase_one() {
    let dir = TempDir::new("z200c-native-text");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativetext"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE Holder = STRUCT (name TEXT(10), n INT);
  DCL t TEXT(10);
  DCL b BOOL;
  DCL c CHAR;
  DCL n INT;
  DCL h Holder;

  Fill: PROC (x TEXT(10) OUT);
    WRITETEXT(x, "abc");
  END Fill;

  Check: PROC (x TEXT(10)) EXCEPTIONS (ASSERTFAIL);
    ASSERT x = "abc";
  END Check;

  SETTEXTINDEX(t, 2);
  ASSERT GETTEXTINDEX(t) = 2;
  WRITETEXT(t, "a");
  ASSERT t = "  a";
  ASSERT GETTEXTINDEX(t) = 0;

  SETTEXTINDEX(t, 3);
  WRITETEXT(t, "%C", 42);
  ASSERT t = "  a42";

  t := "";
  WRITETEXT(t, "%C:%C:%C", TRUE, "Z", 7);
  ASSERT t = "TRUE:Z:7";
  READTEXT(t, "%C:%C:%C", b, c, n);
  ASSERT b = TRUE;
  ASSERT c = 'Z';
  ASSERT n = 7;

  t := "   42";
  READTEXT(t, "%C", n);
  ASSERT n = 42;

  h.name := "hi";
  ASSERT h.name = "hi";

  t := "";
  Fill(t);
  ASSERT t = "abc";
  Check(t);

  BEGIN
    DCL local TEXT(10) INIT := "hi";
    ASSERT local = "hi";
    local := "bye";
    ASSERT local = "bye";
  END;

  BEGIN
    READTEXT(t, "no");
  END
  ON (TEXTFAIL):
    WRITELINE("textfail caught");
  END;
  WRITELINE("text ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativetext");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "textfail caught
text ok
"
    );
}

#[test]
fn native_text_failures_are_clean() {
    let cases = [
        (
            "length",
            r#"
M: MODULE
  DCL t TEXT(3);
  WRITETEXT(t, "abcd");
END M;
"#,
            "TEXTFAIL: text record exceeds the text length",
        ),
        (
            "index",
            r#"
M: MODULE
  DCL t TEXT(3);
  SETTEXTINDEX(t, 4);
END M;
"#,
            "TEXTFAIL: text index is outside the text length",
        ),
    ];
    for (name, source, expected) in cases {
        let dir = TempDir::new(&format!("z200c-native-text-{name}"));
        let package = format!("nativetext{name}");
        std::fs::write(
            dir.join("Chill.toml"),
            format!(
                r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
            ),
        )
        .unwrap();
        std::fs::write(dir.join("src/main.ch"), source).unwrap();
        let output = z200c()
            .arg("compile")
            .arg("--backend=c")
            .arg(&dir)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "compile {name}: stdout: {}
stderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let binary = dir.join(format!("target/z200c/{package}"));
        let run = std::process::Command::new(binary).output().unwrap();
        assert!(!run.status.success());
        assert!(
            String::from_utf8_lossy(&run.stderr).contains(expected),
            "stderr: {}",
            String::from_utf8_lossy(&run.stderr)
        );
    }
}

#[test]
fn compiles_native_integer_widths() {
    let dir = TempDir::new("z200c-native-widths");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativewidths"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a ARRAY(1:2) SHORT_INT;
  DCL s SHORT_INT;
  DCL i INT;

  F: PROC () RETURNS (SHORT_INT);
    RETURN 32767;
  END F;

  a := [32766, 32767];
  ASSERT a(2) = 32767;
  s := F();
  ASSERT s = 32767;
  i := 2147483647;
  ASSERT i = 2147483647;

  BEGIN
    DCL local SHORT_INT INIT := 123;
    ASSERT local = 123;
  END;
  WRITELINE("widths ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativewidths");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "widths ok
"
    );
}

#[test]
fn native_integer_width_failures_are_clean() {
    let cases = [
        (
            "short",
            r#"
M: MODULE
  DCL s SHORT_INT INIT := 32766;
  s := s + 1;
  s := s + 1;
END M;
"#,
            "OVERFLOW: integer value does not fit its mode",
        ),
        (
            "int",
            r#"
M: MODULE
  DCL i INT INIT := 2147483646;
  i := i + 1;
  i := i + 1;
END M;
"#,
            "OVERFLOW: integer value does not fit its mode",
        ),
        (
            "conversion",
            r#"
M: MODULE
  DCL s SHORT_INT;
  DCL l LONG_INT INIT := 40000;
  s := SHORT_INT(l);
END M;
"#,
            "OVERFLOW: integer value does not fit its mode",
        ),
    ];
    for (name, source, expected) in cases {
        let dir = TempDir::new(&format!("z200c-native-width-{name}"));
        let package = format!("nativewidth{name}");
        std::fs::write(
            dir.join("Chill.toml"),
            format!(
                r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
            ),
        )
        .unwrap();
        std::fs::write(dir.join("src/main.ch"), source).unwrap();
        let output = z200c()
            .arg("compile")
            .arg("--backend=c")
            .arg(&dir)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "compile {name}: stdout: {}
stderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let binary = dir.join(format!("target/z200c/{package}"));
        let run = std::process::Command::new(binary).output().unwrap();
        assert!(!run.status.success());
        assert!(
            String::from_utf8_lossy(&run.stderr).contains(expected),
            "stderr: {}",
            String::from_utf8_lossy(&run.stderr)
        );
    }
}

#[test]
fn compiles_native_array_slices() {
    let dir = TempDir::new("z200c-native-slices");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativeslices"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a ARRAY (1:5) INT;
  DCL b ARRAY (1:3) INT;
  DCL c ARRAY (1:2) INT;
  DCL p ARRAY (1:3) INT INIT := [7, 8, 9];
  DCL s ARRAY (1:3) CHARS;
  DCL first INT INIT := 2;
  DCL upper INT INIT := 4;
  DCL size INT INIT := 2;

  Sum: PROC (v ARRAY (1:3) INT) RETURNS (INT);
    RETURN v(1) + v(2) + v(3);
  END Sum;

  a := [10, 20, 30, 40, 50];

  b := a(2:4);
  ASSERT b(1) = 20;
  ASSERT b(3) = 40;

  c := a(2 UP 2);
  ASSERT c(1) = 20;
  ASSERT c(2) = 30;

  ASSERT a(2:3) = [20, 30];
  ASSERT a(2:4) = b;
  ASSERT a(2:4) /= a(1:3);
  ASSERT Sum(a(first:upper)) = 90;
  ASSERT a(first:upper) = b;

  a(2:3) := p(1:2);
  ASSERT a(2) = 7;
  ASSERT a(3) = 8;
  a(4 UP 2) := p(1:2);
  ASSERT a(4) = 7;
  ASSERT a(5) = 8;

  a(first:upper) := p;
  ASSERT a(2) = 7;
  ASSERT a(3) = 8;
  ASSERT a(4) = 9;
  a(first UP size) := p(2:3);
  ASSERT a(2) = 8;
  ASSERT a(3) = 9;

  s := ["a", "b", "c"];
  s(2:3) := ["x", "y"];
  ASSERT s(1) = "a";
  ASSERT s(2) = "x";
  ASSERT s(3) = "y";
  WRITELINE("slices ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativeslices");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "slices ok
"
    );
}

#[test]
fn native_slice_length_mismatch_fails_cleanly() {
    let dir = TempDir::new("z200c-native-slice-length");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativeslicelen"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a ARRAY (1:5) INT;
  DCL first INT INIT := 2;
  DCL upper INT INIT := 3;

  Sum: PROC (v ARRAY (1:3) INT) RETURNS (INT);
    RETURN v(1) + v(2) + v(3);
  END Sum;

  a := [1,2,3,4,5];
  ASSERT Sum(a(first:upper)) = 0;
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativeslicelen");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(!run.status.success());
    assert!(
        String::from_utf8_lossy(&run.stderr).contains("RANGEFAIL: array slice length mismatch"),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn compiles_native_multidimensional_slices() {
    let dir = TempDir::new("z200c-native-multislice");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativemslice"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a ARRAY(1:3, 1:3) INT;
  DCL b ARRAY(2:3, 2:3) INT;
  DCL c ARRAY(1:2, 2:3) INT;

  Sum2: PROC (v ARRAY(2:3, 2:3) INT) RETURNS (INT);
    RETURN v(2,2) + v(2,3) + v(3,2) + v(3,3);
  END Sum2;

  a := [[1, 2, 3], [4, 5, 6], [7, 8, 9]];
  b := a(2:3, 2:3);
  ASSERT b(2, 2) = 5;
  ASSERT b(2, 3) = 6;
  ASSERT b(3, 2) = 8;
  ASSERT b(3, 3) = 9;

  c := a(1:2, 2 UP 2);
  ASSERT c(1, 2) = 2;
  ASSERT c(2, 3) = 6;

  a(2:3, 2:3) := [[20, 21], [22, 23]];
  ASSERT a(2, 2) = 20;
  ASSERT a(2, 3) = 21;
  ASSERT a(3, 2) = 22;
  ASSERT a(3, 3) = 23;
  ASSERT a(1, 1) = 1;
  ASSERT Sum2(a(2:3, 2:3)) = 86;
  ASSERT a(2:3, 2:3) = a(2:3, 2:3);
  WRITELINE("multidim slices ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativemslice");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "multidim slices ok
"
    );
}

#[test]
fn compiles_native_text_formatting() {
    let dir = TempDir::new("z200c-native-text-format");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativetextfmt"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL t TEXT(40);

  t := "";
  WRITETEXT(t, "%C5", 42);
  ASSERT t = "   42";

  t := "";
  WRITETEXT(t, "%CL5", 42);
  ASSERT t = "42   ";

  t := "";
  WRITETEXT(t, "%CE3", 12345);
  ASSERT t = "***";

  t := "";
  WRITETEXT(t, "%B", 10);
  ASSERT t = "1010";

  t := "";
  WRITETEXT(t, "%O", 15);
  ASSERT t = "17";

  t := "";
  WRITETEXT(t, "%H", 255);
  ASSERT t = "ff";

  t := "";
  WRITETEXT(t, "%B5:%C:%H5", 3, "Z", 31);
  ASSERT t = "   11:Z:   1f";

  WRITELINE("text formats ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativetextfmt");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "text formats ok
"
    );
}

#[test]
fn native_refcounted_payloads_are_reclaimed() {
    let dir = TempDir::new("z200c-native-rc");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativrc"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL i INT;
  DCL gs CHARS INIT := "g";
  DCL gp POWERSET INT INIT := [1];
  DCL extra POWERSET INT INIT := [2];
  DCL gt TEXT(10) INIT := "t";
  NEWMODE Holder = STRUCT (s CHARS, p POWERSET INT, t TEXT(10));

  F: PROC (s CHARS) RETURNS (CHARS);
    DCL local CHARS;
    local := s // "!";
    RETURN local;
  END F;

  G: PROC (s CHARS OUT);
    s := "g";
  END G;

  H: PROC (h Holder) RETURNS (Holder);
    DCL copy Holder;
    copy := h;
    copy.s := copy.s // "?";
    RETURN copy;
  END H;

  Make: PROC () RETURNS (ARRAY (1:2) CHARS);
    RETURN ["a", "b"];
  END Make;

  MakeP: PROC () RETURNS (POWERSET INT);
    RETURN [1, 2];
  END MakeP;

  MakeT: PROC () RETURNS (TEXT(10));
    DCL t TEXT(10);
    t := "t";
    RETURN t;
  END MakeT;

  gs := gs // "!";
  gp := gp + extra;
  SETTEXTINDEX(gt, 1);
  WRITETEXT(gt, "x");

  DO FOR i := 1 TO 25;
    BEGIN
      DCL a ARRAY(1:2) CHARS;
      DCL s CHARS;
      DCL p POWERSET INT;
      DCL t TEXT(10);
      DCL h Holder;
      DCL h2 Holder;

      a := ["a", "b"];
      s := F(a(1));
      ASSERT s = "a!";
      a(2) := s;
      ASSERT a(2) = "a!";
      G(s);
      ASSERT s = "g";

      p := [1];
      p := p + extra;
      ASSERT 2 IN p;

      t := "q";
      SETTEXTINDEX(t, 1);
      WRITETEXT(t, "%C", 3);
      ASSERT t = "q3";

      h.s := "h";
      h.p := [1];
      h.t := "t";
      h2 := H(h);
      ASSERT h2.s = "h?";
      ASSERT 1 IN h2.p;
      ASSERT h2.t = "t";

      a := Make();
      ASSERT a(2) = "b";
      p := MakeP();
      ASSERT 2 IN p;
      t := MakeT();
      ASSERT t = "t";
    END;
  OD;
  WRITELINE("rc ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativrc");
    let run = std::process::Command::new(binary)
        .env("Z200C_RC_STATS", "1")
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        stdout.contains("rc ok") && stdout.contains("live-payloads: 0"),
        "stdout: {stdout}"
    );
}

#[test]
fn compiles_native_chars_text_transfer() {
    let dir = TempDir::new("z200c-native-chars-text");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativetextchars"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL s CHARS INIT := "hello";
  DCL v CHARS(10) VARYING;
  DCL n INT;

  WRITETEXT(s, 1, "i");
  ASSERT s = "hillo";
  READTEXT(s, 1, "i");

  v := "abc";
  WRITETEXT(v, 1, "X");
  ASSERT v = "aXc";

  WRITETEXT(v, "%C5", 42);
  ASSERT v = "   42";
  READTEXT(v, "%C", n);
  ASSERT n = 42;

  BEGIN
    DCL small CHARS(3) VARYING;
    small := "abc";
    WRITETEXT(small, "%C", 1234);
  END
  ON (TEXTFAIL):
    WRITELINE("chars textfail");
  END;
  WRITELINE("chars text ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativetextchars");
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "chars textfail
chars text ok
"
    );
}

#[test]
fn compiles_native_text_format_fixture() {
    let dir = TempDir::new("z200c-native-text-format-fixture");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativetextformat"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    let source = std::fs::read_to_string(format!(
        "{}/tests/run_ok/text_format_io.ch",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    std::fs::write(dir.join("src/main.ch"), source).unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativetextformat");
    let run = std::process::Command::new(binary)
        .env("Z200C_RC_STATS", "1")
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(stdout.contains("live-payloads: 0"), "stdout: {stdout}");
}

#[test]
fn compiles_native_association_fixtures() {
    for name in [
        "associations",
        "association_indexed",
        "access_attributes",
        "text_connection",
        "text_indexed_access",
        "text_sub_locations",
    ] {
        let dir = TempDir::new(&format!("z200c-native-{name}"));
        let package = format!("native{}", name.replace('_', ""));
        std::fs::write(
            dir.join("Chill.toml"),
            format!(
                r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
            ),
        )
        .unwrap();
        let source = std::fs::read_to_string(format!(
            "{}/tests/run_ok/{name}.ch",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        std::fs::write(dir.join("src/main.ch"), source).unwrap();
        let output = z200c()
            .arg("compile")
            .arg("--backend=c")
            .arg(&dir)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{name}: stdout: {}
stderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let binary = dir.join(format!("target/z200c/{package}"));
        let run = std::process::Command::new(binary)
            .env("Z200C_RC_STATS", "1")
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{name}: stdout: {}
stderr: {}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        let stdout = String::from_utf8_lossy(&run.stdout);
        assert!(stdout.contains("live-payloads: 0"), "{name}: {stdout}");
    }
}

#[test]
fn native_unwind_cleanup_reclaims_payloads() {
    let dir = TempDir::new("z200c-native-unwind");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativeunwind"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL i INT;
  DCL extra POWERSET INT INIT := [1];

  Outer: DO FOR i := 1 TO 5;
    BEGIN
      DCL s CHARS;
      DCL p POWERSET INT;
      DCL t TEXT(10);
      s := "a" // "b";
      p := extra;
      t := "x";
      EXIT Outer;
    END;
  OD;

  DO FOR i := 1 TO 5;
    BEGIN
      DCL s2 CHARS;
      s2 := "c" // "d";
      IF i = 2 THEN
        EXIT;
      FI;
    END;
  OD;

  DO FOR i := 1 TO 5;
    BEGIN
      DCL s3 CHARS;
      DCL p3 POWERSET INT;
      s3 := "e" // "f";
      p3 := extra;
      BEGIN
        DCL s4 CHARS;
        s4 := "g" // "h";
        CAUSE boom;
      END
      ON (boom):
        WRITELINE("caught");
      END;
    END;
  OD;

  WRITELINE("unwind ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativeunwind");
    let run = std::process::Command::new(binary)
        .env("Z200C_RC_STATS", "1")
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        stdout.contains("unwind ok") && stdout.contains("live-payloads: 0"),
        "stdout: {stdout}"
    );
}

#[test]
fn compiles_native_float_fixture() {
    let dir = TempDir::new("z200c-native-float");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativefloat"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    let source = std::fs::read_to_string(format!(
        "{}/tests/run_ok/floats.ch",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    std::fs::write(dir.join("src/main.ch"), source).unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativefloat");
    let run = std::process::Command::new(binary)
        .env("Z200C_RC_STATS", "1")
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(stdout.contains("live-payloads: 0"), "stdout: {stdout}");
}

#[test]
fn native_dereferenced_text_sub_locations() {
    let dir = TempDir::new("z200c-native-textsub-deref");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativetextsubderef"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL t1 TEXT(20);
  DCL t2 TEXT(20);
  DCL s CHARS(20) VARYING INIT := "hello";
  DCL r REF CHARS(20) VARYING;
  DCL aref REF ACCESS CHARS;
  DCL assoc ASSOCIATION;

  SETTEXTRECORD(t1, s);
  ASSERT t1 = "hello";
  s := "world";
  ASSERT t1 = "world";

  r := GETTEXTRECORD(t1);
  SETTEXTRECORD(t2, r->);
  ASSERT t2 = "world";
  r-> := "ref!";
  ASSERT t1 = "ref!";
  ASSERT t2 = "ref!";
  ASSERT s = "ref!";

  ASSOCIATE(assoc, "/tmp/z200c-textsub-deref-test.txt");
  IF EXISTING(assoc) THEN
    DELETE(assoc);
  FI;
  CREATE(assoc);
  aref := GETTEXTACCESS(t1);
  CONNECT(aref->, assoc, WRITEONLY);
  ASSERT GETUSAGE(aref->) = WRITEONLY;
  WRITETEXT(t1, "file");
  DISCONNECT(aref->);
  DELETE(assoc);
  DISSOCIATE(assoc);
  WRITELINE("text sub deref ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativetextsubderef");
    let run = std::process::Command::new(binary)
        .env("Z200C_RC_STATS", "1")
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        stdout.contains("text sub deref ok") && stdout.contains("live-payloads: 0"),
        "stdout: {stdout}"
    );
}

#[test]
fn compiles_native_association_arrays() {
    let dir = TempDir::new("z200c-native-assoc-array");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativeassocarray"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL assocs ARRAY(1:2) ASSOCIATION;
  DCL copy ARRAY(1:2) ASSOCIATION;

  copy := assocs;
  WRITELINE("association arrays ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join("target/z200c/nativeassocarray");
    let run = std::process::Command::new(binary)
        .env("Z200C_RC_STATS", "1")
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        stdout.contains("association arrays ok") && stdout.contains("live-payloads: 0"),
        "stdout: {stdout}"
    );
}

#[test]
fn native_run_ok_fixture_gate() {
    let manifest = std::fs::read_to_string(format!(
        "{}/tests/native_run_ok.txt",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    for line in manifest.lines() {
        let name = line.trim();
        if name.is_empty() || name.starts_with('#') {
            continue;
        }
        let source_path = format!("{}/tests/run_ok/{name}.ch", env!("CARGO_MANIFEST_DIR"));
        assert!(
            std::path::Path::new(&source_path).exists(),
            "missing native conformance fixture `{name}`"
        );
        let dir = TempDir::new(&format!("z200c-native-gate-{name}"));
        let package = format!("nativegate{}", name.replace('_', ""));
        std::fs::write(
            dir.join("Chill.toml"),
            format!(
                r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
            ),
        )
        .unwrap();
        let source = std::fs::read_to_string(source_path).unwrap();
        std::fs::write(dir.join("src/main.ch"), source).unwrap();
        let output = z200c()
            .arg("compile")
            .arg("--backend=c")
            .arg(&dir)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{name}: compile failed
stdout: {}
stderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let binary = dir.join(format!("target/z200c/{package}"));
        let run = std::process::Command::new(binary)
            .env("Z200C_RC_STATS", "1")
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{name}: run failed
stdout: {}
stderr: {}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        let stdout = String::from_utf8_lossy(&run.stdout);
        assert!(
            stdout.contains("live-payloads: 0"),
            "{name}: expected zero live payloads, got:
{stdout}"
        );
    }
}

fn llvm_compiler_available() -> bool {
    std::process::Command::new("clang")
        .arg("--version")
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

#[test]
fn check_accepts_top_level_mode_definitions() {
    let dir = TempDir::new("z200c-top-level-modes");
    let script = dir.join("modes.ch");
    std::fs::write(
        &script,
        r#"
SYNMODE TopLevel = MODULE SPEC
  GRANT Value;
  DCL Value INT;
END TopLevel;

SYNMODE TopLevel = MODULE BODY
  DCL hidden INT;
END TopLevel;

M: MODULE
  SEIZE TopLevel;
  DCL object TopLevel;
  object.Value := 1;
END M;
"#,
    )
    .unwrap();
    let output = z200c().arg("check").arg(&script).output().unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn run_top_level_mode() {
    let dir = TempDir::new("z200c-top-level-mode-run");
    let script = dir.join("mode.ch");
    std::fs::write(
        &script,
        r#"
SYNMODE Counter = MODULE SPEC
  GRANT Value, Inc;
  DCL Value RANGE(0:10);
  Inc: PROC() END Inc;
END Counter;

SYNMODE Counter = MODULE BODY
  Inc: PROC();
    Value +:= 1;
  END Inc;
END Counter;

M: MODULE
  SEIZE Counter;
  DCL c Counter;
  c.Value := 0;
  c.Inc();
  ASSERT c.Value = 1;
  WRITELINE("top-level mode ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c().arg("run").arg(&script).output().unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("top-level mode ok"));
}

#[test]
fn range_modes_compile_native() {
    let dir = TempDir::new("z200c-range-native");
    let package = "z200crangenative";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL x RANGE(0:5);
  DCL y RANGE(0:5) INIT := 2;
  x := 3;
  x +:= 1;
  ASSERT x = 4;
  ASSERT y = 2;
  WRITELINE("range native ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "range native ok\n");
}

#[test]
fn range_bounds_fail_native() {
    let dir = TempDir::new("z200c-range-native-fail");
    let package = "z200crangenativefail";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL x RANGE(0:5);
  x := 6;
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(output.status.success());
    let binary = dir.join(format!("target/z200c/{package}"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(!run.status.success());
    assert!(
        String::from_utf8_lossy(&run.stderr).contains("RANGEFAIL"),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn range_return_bounds_fail_native() {
    let dir = TempDir::new("z200c-range-return");
    let package = "z200crangereturn";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  Bad: PROC(n INT) RETURNS(RANGE(0:5));
    RETURN n;
  END Bad;
  DCL x RANGE(0:5);
  x := Bad(3);
  ASSERT x = 3;
  x := Bad(6);
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(output.status.success());
    let binary = dir.join(format!("target/z200c/{package}"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(!run.status.success());
    assert!(
        String::from_utf8_lossy(&run.stderr).contains("RANGEFAIL"),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn synonym_constants_compile() {
    let dir = TempDir::new("z200c-synonyms");
    let package = "z200csynonyms";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"M: MODULE
  SYN Length = 5;
  SYN Double = 2 * Length;
  DCL a ARRAY(1:Length) INT;
  a(Length) := Double + 1;
  ASSERT a(5) = 11;
  WRITELINE("synonyms ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "synonyms ok\n");
}

#[test]
fn struct_literals_compile() {
    let dir = TempDir::new("z200c-struct-literals");
    let package = "z200cstructliterals";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"M: MODULE
  NEWMODE P = STRUCT(a INT, b BOOL, s CHARS);
  NEWMODE Q = STRUCT(p P, tag CHARS);
  DCL x P;
  DCL y P;
  DCL q Q;
  DCL initial P INIT := [7, TRUE, "init"];
  x := [1, FALSE, "one"];
  y := x;
  y.s := "changed";
  ASSERT x.s = "one";
  q := [[2, TRUE, "two"], "outer"];
  ASSERT q.p.a = 2;
  ASSERT q.p.s = "two";
  ASSERT q.tag = "outer";
  ASSERT initial.s = "init";
  WRITELINE("struct literals ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "struct literals ok\n");
}

#[test]
fn llvm_compiles_hello() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-hello");
    let package = "llvmhello";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  WRITELINE("Hello, llvm!");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "Hello, llvm!
"
    );
}

#[test]
fn llvm_compiles_synonyms() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-synonyms");
    let package = "llvmsynonyms";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"M: MODULE
  SYN Length = 5;
  SYN Double = 2 * Length;
  DCL a ARRAY(1:Length) INT;
  a(Length) := Double + 1;
  ASSERT a(5) = 11;
  WRITELINE("synonyms ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "synonyms ok\n");
}

#[test]
fn llvm_compiles_struct_literals() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-struct-literals");
    let package = "llvmstructliterals";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"M: MODULE
  NEWMODE P = STRUCT(a INT, b BOOL, s CHARS);
  NEWMODE Q = STRUCT(p P, tag CHARS);
  DCL x P;
  DCL y P;
  DCL q Q;
  DCL initial P INIT := [7, TRUE, "init"];
  x := [1, FALSE, "one"];
  y := x;
  y.s := "changed";
  ASSERT x.s = "one";
  q := [[2, TRUE, "two"], "outer"];
  ASSERT q.p.a = 2;
  ASSERT q.p.s = "two";
  ASSERT q.tag = "outer";
  ASSERT initial.s = "init";
  WRITELINE("struct literals ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "struct literals ok\n");
}

#[test]
fn llvm_compiles_ranges() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-ranges");
    let package = "llvmranges";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  Bad: PROC(n INT) RETURNS(RANGE(0:5));
    RETURN n;
  END Bad;
  Take: PROC(v RANGE(0:5)) RETURNS(INT);
    RETURN v;
  END Take;
  DCL x RANGE(0:5);
  DCL y RANGE(0:5) INIT := 2;
  x := 3;
  x +:= 1;
  ASSERT x = 4;
  ASSERT y = 2;
  x := Bad(5);
  ASSERT x = 5;
  ASSERT Take(x) = 5;
  WRITELINE("llvm ranges ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "llvm ranges ok\n");
}

#[test]
fn llvm_range_bounds_fail_cleanly() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-range-fail");
    let package = "llvmrangefail";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  Bad: PROC() RETURNS(RANGE(0:5));
    RETURN 6;
  END Bad;
  DCL x RANGE(0:5);
  x := Bad();
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(output.status.success());
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(!run.status.success());
    assert!(
        String::from_utf8_lossy(&run.stderr).contains("RANGEFAIL"),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn llvm_compiles_exception_handlers() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-exceptions");
    let package = "llvmexceptions";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL log INT := 0;

  Helper: PROC() EXCEPTIONS(from_callee);
    CAUSE from_callee;
  END Helper;

  BEGIN
    ASSERT 1 = 2;
  END
  ON (ASSERTFAIL):
    log := 1;
  END;
  ASSERT log = 1;

  BEGIN
    DCL zero INT INIT := 0;
    log := 100 / zero;
  END
  ON (OVERFLOW):
    log := 2;
  END;
  ASSERT log = 2;

  BEGIN
    DCL xs ARRAY(1:2) INT;
    xs(9) := 1;
  END
  ON (RANGEFAIL):
    log := 3;
  END;
  ASSERT log = 3;

  BEGIN
    CAUSE other;
  END
  ON (inner):
    log := 99;
  ELSE
    log := 4;
  END;
  ASSERT log = 4;

  BEGIN
    BEGIN
      CAUSE deep;
    END
    ON (deep):
      log := 5;
    END;
  END;
  ASSERT log = 5;

  BEGIN
    Helper();
  END
  ON (from_callee):
    log := 6;
  END;
  ASSERT log = 6;

  BEGIN
    log := 7;
  END
  ON (inner):
    log := 99;
  END;
  ASSERT log = 7;

  BEGIN
    BEGIN
      CAUSE rethrown;
    END
    ON (other):
      log := 99;
    END;
  END
  ON (rethrown):
    log := 8;
  END;
  ASSERT log = 8;

  WRITELINE("llvm exceptions ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout), "llvm exceptions ok\n");
}

#[test]
fn llvm_unhandled_exception_fails_cleanly() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-unhandled");
    let package = "llvmunhandled";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  CAUSE boom;
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(output.status.success());
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(!run.status.success());
    assert!(
        String::from_utf8_lossy(&run.stderr).contains("unhandled exception: boom"),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn llvm_compiles_text_locations() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-text");
    let package = "llvmtext";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE Rec = STRUCT(label TEXT(8), count INT);

  DCL greeting TEXT(20) INIT := "hello";
  DCL copy TEXT(20);
  DCL rec Rec;
  DCL text TEXT(40);
  DCL chars CHARS;
  DCL number INT;
  DCL indexed TEXT(20) 0:3;

  local_text: PROC() EXCEPTIONS(ASSERTFAIL);
    DCL local TEXT(12) INIT := "local text";
    WRITELINE(local);
    local := "changed";
    WRITELINE(local);
  END local_text;

  copy := greeting;
  WRITELINE(copy);

  greeting := "within twenty chars";
  WRITELINE(greeting);

  rec.label := "struct";
  rec.count := 3;
  WRITELINE(rec.label);
  ASSERT rec.count = 3;

  chars := "";
  WRITETEXT(chars, "%C5", 42);
  WRITELINE(chars);

  text := "";
  WRITETEXT(text, "n=%CV", 4, 7);
  WRITELINE(text);

  chars := "xx12";
  READTEXT(chars, 2, "%C", number);
  ASSERT number = 12;

  chars := "";
  WRITETEXT(chars, "%2(%C:%C %)", 1, 2, 3, 4);
  WRITELINE(chars);

  indexed := "";
  WRITETEXT(indexed, 2, "two");
  WRITELINE(indexed);

  chars := "";
  WRITETEXT(chars, "a%!b%-c%=d");
  WRITELINE(chars);

  SETTEXTINDEX(text, 2);
  ASSERT GETTEXTINDEX(text) = 2;
  WRITETEXT(text, "a");
  ASSERT GETTEXTINDEX(text) = 0;
  ASSERT greeting = "within twenty chars";

  local_text();
  WRITELINE("llvm text ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "hello\nwithin twenty chars\nstruct\n   42\nn=   7\n1:2 3:4 \n  two\nabcd\nlocal text\nchanged\nllvm text ok\n"
    );
}

#[test]
fn llvm_checks_integer_mode_bounds() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-int-bounds");
    let package = "llvmintbounds";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE Rec = STRUCT(value SHORT_INT);

  DCL log INT := 0;
  DCL a SHORT_INT INIT := 32767;
  DCL b SHORT_INT INIT := 20000;
  DCL c SHORT_INT;
  DCL wide INT := 40000;
  DCL rec Rec;
  DCL values ARRAY(1:2) SHORT_INT;
  DCL out_value SHORT_INT := 0;

  Take: PROC(v SHORT_INT) RETURNS(SHORT_INT) EXCEPTIONS(OVERFLOW);
    RETURN v;
  END Take;

  Fill: PROC(p SHORT_INT OUT) EXCEPTIONS(OVERFLOW);
    p := SHORT_INT(wide);
  END Fill;

  BEGIN
    a +:= 1;
  END
  ON (OVERFLOW):
    log := 1;
  END;
  ASSERT log = 1;

  BEGIN
    c := b + b;
  END
  ON (OVERFLOW):
    log := 2;
  END;
  ASSERT log = 2;

  BEGIN
    a := SHORT_INT(wide);
  END
  ON (OVERFLOW):
    log := 3;
  END;
  ASSERT log = 3;

  BEGIN
    rec.value := SHORT_INT(wide);
  END
  ON (OVERFLOW):
    log := 4;
  END;
  ASSERT log = 4;

  BEGIN
    values(1) := SHORT_INT(wide);
  END
  ON (OVERFLOW):
    log := 5;
  END;
  ASSERT log = 5;

  BEGIN
    ASSERT Take(SHORT_INT(wide)) = SHORT_INT(0);
  END
  ON (OVERFLOW):
    log := 6;
  END;
  ASSERT log = 6;

  BEGIN
    Fill(out_value);
  END
  ON (OVERFLOW):
    log := 7;
  END;
  ASSERT log = 7;

  a := Take(3);
  ASSERT a = 3;

  WRITELINE("llvm integer bounds ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm integer bounds ok
"
    );
}

#[test]
fn llvm_compiles_powersets() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-powersets");
    let package = "llvmps";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE Rec = STRUCT(s POWERSET CHAR, n INT);

  DCL letters POWERSET CHAR;
  DCL digits POWERSET INT;
  DCL flags POWERSET BOOL;
  DCL a POWERSET CHAR;
  DCL b POWERSET CHAR;
  DCL small POWERSET CHAR;
  DCL global POWERSET INT;
  DCL rec Rec;
  DCL extra POWERSET CHAR;
  DCL first POWERSET CHAR;
  DCL sets ARRAY(1:2) POWERSET CHAR;
  DCL copy_sets ARRAY(1:2) POWERSET CHAR;

  Identity: PROC(x POWERSET CHAR) RETURNS(POWERSET CHAR) EXCEPTIONS(ASSERTFAIL);
    RETURN x;
  END Identity;

  letters := ['A':'C', 'x'];
  ASSERT 'A' IN letters;
  ASSERT 'B' IN letters;
  ASSERT 'C' IN letters;
  ASSERT 'x' IN letters;
  ASSERT NOT ('D' IN letters);
  ASSERT letters = ['A', 'B', 'C', 'x'];

  digits := [1, 3:5];
  ASSERT 1 IN digits;
  ASSERT 3 IN digits;
  ASSERT 5 IN digits;
  ASSERT NOT (2 IN digits);
  ASSERT digits = [1, 3, 4, 5];

  flags := [TRUE];
  ASSERT TRUE IN flags;
  ASSERT NOT (FALSE IN flags);

  a := ['A':'C'];
  b := ['B':'D'];
  ASSERT a + b = ['A':'D'];
  ASSERT a * b = ['B':'C'];
  ASSERT a - b = ['A'];

  small := ['A'];
  ASSERT small <= a;
  ASSERT a >= small;
  ASSERT NOT (a <= small);

  a := [];
  ASSERT a = [];
  ASSERT NOT ('A' IN a);

  global := [1:3];
  ASSERT 2 IN global;

  a := Identity(['A':'C']);
  ASSERT 'B' IN a;
  rec.s := a;
  rec.n := 3;
  ASSERT 'C' IN rec.s;
  ASSERT rec.n = 3;

  extra := ['z'];
  first := ['A'];
  ASSERT (a + extra) - first = ['B':'C', 'z'];

  sets(1) := ['A':'B'];
  sets(2) := ['B'];
  ASSERT sets(1) = ['A':'B'];
  ASSERT 'A' IN sets(1);
  ASSERT sets(1) + sets(2) = ['A':'B'];
  copy_sets := sets;
  ASSERT copy_sets(1) = sets(1);
  ASSERT 'B' IN copy_sets(2);
  sets(1) := ['C'];
  ASSERT 'C' IN sets(1);
  ASSERT NOT ('C' IN copy_sets(1));

  WRITELINE("llvm powersets ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm powersets ok
"
    );
}

#[test]
fn llvm_compiles_seized_variables() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-seize");
    let package = "llvmseize";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
sources = ["src/library.ch"]
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/library.ch"),
        r#"
Library: MODULE
  GRANT value;
  DCL value INT INIT := 41;
END Library;
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
Main: MODULE
  SEIZE value;
  ASSERT value = 41;
  value := value + 5;
  ASSERT value = 46;
  WRITELINE("llvm seized variables ok");
END Main;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm seized variables ok
"
    );
}

#[test]
fn llvm_compiles_buffer_declarations() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-buffers");
    let package = "llvmbuffers";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE Record = STRUCT(value INT, name CHARS(8));
  DCL queue BUFFER(16) Record;
  DCL numbers BUFFER INT;
  DCL local BUFFER(4) SHORT_INT;

  WRITELINE("llvm buffers ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm buffers ok
"
    );
}

#[test]
fn llvm_compiles_imported_modes() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-imported-modes");
    let package = "llvmimportedmodes";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
sources = ["src/types.ch"]
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/types.ch"),
        r#"
Types: MODULE
  NEWMODE Point = STRUCT (x INT, y INT);
  NEWMODE Color = SET(red, green, blue);
  GRANT Point, Color;
END Types;
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
Use: MODULE
  SEIZE Point, Color;
  DCL p Point;
  DCL c Color;
  DCL grid ARRAY(1:2) Point;
  NEWMODE Line = STRUCT (a Point, b Point);
  DCL l Line;

  p.x := 1;
  p.y := 2;
  c := green;
  ASSERT c = green;
  ASSERT c /= red;

  grid(1).x := 3;
  grid(2).y := 4;
  l.a := p;
  l.b := grid(1);
  ASSERT l.a.x = 1;
  ASSERT l.b.x = 3;
  ASSERT grid(2).y = 4;

  WRITELINE("llvm imported modes ok");
END Use;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm imported modes ok
"
    );
}

#[test]
fn llvm_compiles_labelled_array_literals() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-labelled-arrays");
    let package = "llvmlabelled";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a ARRAY (1:4) INT;
  DCL b ARRAY (0:3) INT;
  DCL c ARRAY (1:3) INT;

  a := (: (1, 2): 5, (3): 7, (ELSE): 9 :);
  ASSERT a = [5, 5, 7, 9];

  b := [ (0:1): 10, (2:3): 20 ];
  ASSERT b = [10, 10, 20, 20];

  c := [ (*): 3 ];
  ASSERT c = [3, 3, 3];

  WRITELINE("llvm labelled arrays ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm labelled arrays ok
"
    );
}

#[test]
fn llvm_compiles_associations() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-associations");
    let package = "llvmassoc";
    let records = dir.join("records.txt");
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        format!(
            r#"
M: MODULE
  DCL assoc ASSOCIATION;
  DCL file ACCESS (0:3) CHARS;
  DCL line CHARS;
  DCL t TEXT(20);
  DCL aref REF ASSOCIATION;

  ASSERT NOT ISASSOCIATED(assoc);
  ASSOCIATE(assoc, "{}");
  ASSERT ISASSOCIATED(assoc);
  ASSERT NOT EXISTING(assoc);
  CREATE(assoc);
  ASSERT EXISTING(assoc);
  ASSERT READABLE(assoc);
  ASSERT WRITEABLE(assoc);
  ASSERT NOT INDEXABLE(assoc);
  ASSERT SEQUENCIBLE(assoc);
  ASSERT NOT VARIABLE(assoc);

  CONNECT(file, assoc);
  ASSERT GETUSAGE(file) = READWRITE;
  WRITERECORD(file, "zero");
  WRITERECORD(file, "one");
  DISCONNECT(file);

  CONNECT(file, assoc, READONLY, FIRST);
  READRECORD(file, line);
  ASSERT line = "zero";
  READRECORD(file, 3, line);
  ASSERT OUTOFFILE(file);
  DISCONNECT(file);

  CONNECT(file, assoc, READWRITE, FIRST, 1);
  aref := GETASSOCIATION(file);
  ASSERT aref /= NULL;
  READRECORD(file, line);
  ASSERT line = "one";
  DISCONNECT(file);

  CONNECT(t, assoc, WRITEONLY);
  ASSERT GETUSAGE(t) = WRITEONLY;
  WRITETEXT(t, "hello");
  DISCONNECT(t);

  CONNECT(t, assoc, READONLY, FIRST);
  READTEXT(t, "hello");
  ASSERT t = "hello";
  DISCONNECT(t);

  DELETE(assoc);
  ASSERT NOT EXISTING(assoc);
  DISSOCIATE(assoc);
  ASSERT NOT ISASSOCIATED(assoc);

  WRITELINE("llvm associations ok");
END M;
"#,
            records.display()
        ),
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm associations ok\n"
    );
}

#[test]
fn llvm_compiles_moreta_objects() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-moreta");
    let package = "llvmmoreta";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL destroyed INT := 0;
  DCL log INT := 0;

  NEWMODE Base = MODULE SPEC
    DCL value INT;
  END Base;

  NEWMODE Base = MODULE BODY
    DCL value INT INIT := 4;
    BaseInc: PROC (n INT) RETURNS (INT);
      value := value + n;
      RETURN value;
    END BaseInc;
  END Base;

  NEWMODE Derived = MODULE BODY BASED_ON Base
    DCL extra INT INIT := value + 1;
    Total: PROC () RETURNS (INT);
      RETURN value + extra;
    END Total;
  END Derived;

  NEWMODE Checked = MODULE BODY
    DCL value INT INIT := 1;

    Init: PROC (n INT) CONSTR;
      value := n;
    END Init;

    Fin: PROC () DESTR;
      destroyed := destroyed + 1;
    END Fin;

    Add: PROC (n INT) RETURNS (INT);
      SELF.value := SELF.value + n;
      RETURN SELF.value;
    END Add;

    Set: PROC (n INT);
      value := n;
    END Set;

    INVARIANT value >= 0
  END Checked;

  DCL d Derived;
  DCL c Checked (3);

  ASSERT d.value = 4;
  ASSERT d.extra = 5;
  ASSERT d.BaseInc(1) = 5;
  ASSERT d.Total() = 10;

  ASSERT c.value = 3;
  ASSERT c.Add(2) = 5;
  ASSERT c.value = 5;

  BEGIN
    c.Set(-1);
  END
  ON (INVFAIL):
    log := 1;
  END;
  ASSERT log = 1;

  WRITELINE("llvm moreta ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm moreta ok
"
    );
}

#[test]
fn llvm_compiles_moreta_lifetimes() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-moreta-lifetime");
    let package = "llvmmoretalife";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL destroyed INT := 0;

  NEWMODE Holder = MODULE BODY
    NEWMODE Point = STRUCT (x INT, y INT);
    DCL p Point;

    Init: PROC (a INT, b INT) CONSTR;
      SELF.p.x := a;
      SELF.p.y := b;
    END Init;

    Fin: PROC () DESTR;
      destroyed := destroyed + 1;
    END Fin;

    Sum: PROC () RETURNS (INT);
      RESULT SELF.p.x + SELF.p.y;
    END Sum;

    Bump: PROC ();
      SELF.p.x := SELF.p.x + 1;
      SELF.p.y := SELF.p.y + 1;
    END Bump;
  END Holder;

  DCL h Holder (3, 4);
  DCL other Holder!Point;
  DCL p REF Holder;

  ASSERT h.p.x = 3;
  ASSERT h.Sum() = 7;
  h.Bump();
  ASSERT h.Sum() = 9;

  other.x := 10;
  other.y := 20;
  ASSERT other.x + other.y = 30;

  p := ALLOCATE(Holder, (5, 6));
  ASSERT p->.Sum() = 11;
  p->.Bump();
  ASSERT p->.Sum() = 13;
  TERMINATE(p);

  ASSERT destroyed = 1;
  WRITELINE("llvm moreta lifetimes ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm moreta lifetimes ok
"
    );
}

#[test]
fn llvm_compiles_base_calls() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-base-calls");
    let package = "llvmbasecalls";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
SYNMODE Base = MODULE SPEC
  GRANT Value, Inc;
  DCL Value INT;
  Inc: PROC() END Inc;
END Base;

SYNMODE Base = MODULE BODY
  Inc: PROC();
    Value +:= 1;
  END Inc;
END Base;

SYNMODE Derived = MODULE SPEC BASED_ON Base
  GRANT Value, Inc;
  Inc: PROC() REIMPLEMENT END Inc;
END Derived;

SYNMODE Derived = MODULE BODY BASED_ON Base
  Inc: PROC() REIMPLEMENT;
    Base!Inc();
    Value +:= 10;
  END Inc;
END Derived;

M: MODULE
  DCL d Derived;
  d.Value := 0;
  d.Inc();
  ASSERT d.Value = 11;
  WRITELINE("llvm base calls ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm base calls ok
"
    );
}

#[test]
fn llvm_compiles_heap_references() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-references");
    let package = "llvmrefs";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE Cell = STRUCT(value INT, next REF Cell);

  DCL p REF Cell;
  DCL q REF Cell;
  DCL n INT INIT := 5;
  DCL r REF INT;
  DCL ptr PTR;
  DCL raw ROW CHARS(5);
  DCL stack_ref REF INT;

  r := ->n;
  ASSERT r-> = 5;
  r-> := 7;
  ASSERT n = 7;

  p := ALLOCATE(Cell);
  p->.value := 1;
  p->.next := NULL;
  ASSERT p->.next = NULL;

  q := ALLOCATE(Cell);
  q->.value := 2;
  q->.next := NULL;
  p->.next := q;
  ASSERT p->.next = q;
  ASSERT p->.next->.value = 2;

  ASSERT p /= NULL;
  ASSERT NULL = NULL;
  ptr := p;
  ASSERT ptr->Cell.value = 1;
  TERMINATE(ptr);

  raw := ALLOCATE(CHARS(5), "hello");
  ASSERT raw-> = "hello";
  raw-> := "world";
  ASSERT raw-> = "world";
  TERMINATE(raw);

  stack_ref := GETSTACK(INT, 3);
  ASSERT stack_ref-> = 3;
  TERMINATE(stack_ref);

  WRITELINE("llvm heap references ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary)
        .env("Z200C_RC_STATS", "1")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(stdout.contains("llvm heap references ok"), "{stdout}");
    assert!(stdout.contains("live-payloads: 0"), "{stdout}");
}

#[test]
fn llvm_compiles_processes() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-processes");
    let package = "llvmprocesses";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL counter INT INIT := 0;
  DCL marker INT INIT := 0;
  SIGNAL worker_done, marker_done;

  Worker: PROCESS (n INT);
    DCL i INT;
    DO FOR i := 1 TO n;
      counter := counter + 1;
    OD;
    ASSERT counter = n;
    SEND worker_done;
  END Worker;

  Marker: PROCESS ();
    marker := 7;
    ASSERT marker = 7;
    SEND marker_done;
  END Marker;

  Stopper: PROCESS ();
    STOP;
    ASSERT FALSE;
  END Stopper;

  START Worker(3);
  START Marker();
  START Stopper();
  RECEIVE CASE
    (worker_done):
  ESAC;
  RECEIVE CASE
    (marker_done):
  ESAC;
  ASSERT counter = 3;
  ASSERT marker = 7;

  WRITELINE("llvm processes ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm processes ok
"
    );
}

#[test]
fn llvm_compiles_events() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-events");
    let package = "llvmevents";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL ready EVENT;
  DCL one_slot EVENT(2);
  DCL first INT INIT := 0;
  DCL second INT INIT := 0;

  Waiter: PROCESS ();
    DELAY ready;
    ASSERT first = 1;
  END Waiter;

  Signaler: PROCESS ();
    first := 1;
    CONTINUE ready;
  END Signaler;

  Single: PROCESS ();
    DELAY one_slot PRIORITY 5;
    ASSERT second = 2;
  END Single;

  Waker: PROCESS ();
    second := 2;
    CONTINUE one_slot;
  END Waker;

  START Waiter();
  START Signaler();
  START Single();
  START Waker();
  CONTINUE ready;

  WRITELINE("llvm events ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm events ok
"
    );
}

#[test]
fn llvm_compiles_timers() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-timers");
    let package = "llvmtimers";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL never EVENT;
  DCL ready EVENT;
  DCL x INT INIT := 0;
  DCL y INT INIT := 0;
  DCL z INT INIT := 0;
  DCL count INT INIT := 0;

  Timed: PROCESS ();
    AFTER MILLISECS(5) DELAY IN
      DELAY never;
    TIMEOUT
      x := 1;
    END;
    ASSERT x = 1;
  END Timed;

  Absolute: PROCESS ();
    AT ABSTIME() IN
      DELAY never;
    TIMEOUT
      y := 1;
    END;
    ASSERT y = 1;
  END Absolute;

  Cyclic: PROCESS ();
    CYCLE MILLISECS(1) IN
      count := count + 1;
      IF count = 2 THEN
        EXIT;
      FI;
    END;
    ASSERT count = 2;
  END Cyclic;

  Signaler: PROCESS ();
    z := 3;
    CONTINUE ready;
  END Signaler;

  START Timed();
  START Absolute();
  START Cyclic();
  START Signaler();
  DELAY ready;
  ASSERT z = 3;

  WRITELINE("llvm timers ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary)
        .env("Z200C_VIRTUAL_TIME", "1")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm timers ok
"
    );
}

#[test]
fn llvm_compiles_signals() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-signals");
    let package = "llvmsignals";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  SIGNAL go = (INT), ping, never_signal;

  DCL got INT INIT := 0;
  DCL after INT INIT := 0;
  DCL else_value INT INIT := 0;
  DCL timed INT INIT := 0;
  DCL never EVENT;

  Receiver: PROCESS ();
    RECEIVE CASE
      (go IN n):
        got := n;
        ASSERT got = 42;
      (ping):
        got := 1;
    ESAC;

    RECEIVE CASE
      (ping):
        after := 100;
    ESAC;

    RECEIVE CASE
      (never_signal):
        else_value := 1;
      ELSE
        else_value := 2;
    ESAC;
    ASSERT else_value = 2;
  END Receiver;

  Sender: PROCESS ();
    SEND go(42);
    SEND ping;
  END Sender;

  TimedReceive: PROCESS ();
    AFTER MILLISECS(5) DELAY IN
      RECEIVE CASE
        (never_signal):
          timed := 99;
      ESAC;
    TIMEOUT
      timed := 3;
    END;
    ASSERT timed = 3;
  END TimedReceive;

  START Receiver();
  START Sender();
  START TimedReceive();

  WRITELINE("llvm signals ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary)
        .env("Z200C_VIRTUAL_TIME", "1")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm signals ok
"
    );
}

#[test]
fn llvm_compiles_buffers_and_instances() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-buffers");
    let package = "llvmbuffers2";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  SIGNAL go = (INT);
  DCL gate EVENT;
  DCL done EVENT;
  DCL b BUFFER(2) INT;
  DCL receiver INSTANCE;
  DCL sender INSTANCE;
  DCL got INT INIT := 0;
  DCL got_buf INT INIT := 0;

  Receiver: PROCESS ();
    DCL s INSTANCE;
    DCL bs INSTANCE;
    receiver := THIS;
    DELAY gate;
    RECEIVE CASE SET s;
      (go IN n):
        ASSERT s = sender;
        got := n;
    ESAC;
    RECEIVE CASE SET bs;
      (b IN v):
        ASSERT bs = sender;
        got_buf := v;
    ESAC;
    CONTINUE done;
  END Receiver;

  Sender: PROCESS ();
    sender := THIS;
    SEND go(7) TO receiver;
    SEND b(9);
    CONTINUE gate;
  END Sender;

  START Receiver();
  START Sender();
  DELAY done;

  ASSERT got = 7;
  ASSERT got_buf = 9;

  WRITELINE("llvm buffers and instances ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm buffers and instances ok
"
    );
}

#[test]
fn llvm_compiles_region_event_components() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-region-events");
    let package = "llvmregionevents";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
SYNMODE Base = MODULE SPEC
  GRANT Produce, Consume;
  DCL Value INT INIT := 0;
  DCL Started EVENT;
  DCL Ready EVENT;
  Produce: PROC(n INT) END Produce;
  Consume: PROC() RETURNS(INT) END Consume;
END Base;

SYNMODE Base = MODULE BODY
  Produce: PROC(n INT);
    DELAY Started;
    Value := n;
    CONTINUE Ready;
  END Produce;
  Consume: PROC() RETURNS(INT);
    CONTINUE Started;
    DELAY Ready;
    RETURN Value;
  END Consume;
END Base;

SYNMODE R = REGION SPEC BASED_ON Base
END R;
SYNMODE R = REGION BODY BASED_ON Base
END R;

M: MODULE
  SEIZE R;
  DCL r R;
  Producer: PROCESS();
    r.Produce(7);
  END Producer;
  Consumer: PROCESS();
    ASSERT r.Consume() = 7;
  END Consumer;
  START Producer();
  START Consumer();
  WRITELINE("llvm region events ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm region events ok\n"
    );
}

#[test]
fn llvm_compiles_delay_case() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-delay-case");
    let package = "llvmdelaycase";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a EVENT;
  DCL b EVENT;
  DCL x INT INIT := 0;
  DCL y INT INIT := 0;

  Waiter: PROCESS ();
    DELAY CASE
      (a):
        x := 1;
      (b):
        x := 2;
    ESAC;
    ASSERT x = 2;
  END Waiter;

  Signaler: PROCESS ();
    CONTINUE b;
  END Signaler;

  Timed: PROCESS ();
    AFTER MILLISECS(5) DELAY IN
      DELAY CASE
        (a):
          y := 1;
      ESAC;
    TIMEOUT
      y := 9;
    END;
    ASSERT y = 9;
  END Timed;

  START Waiter();
  START Signaler();
  START Timed();
  WRITELINE("llvm delay case ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary)
        .env("Z200C_VIRTUAL_TIME", "1")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout), "llvm delay case ok\n");
}

#[test]
fn llvm_compiles_regions() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-regions");
    let package = "llvmregions";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE Counter = REGION BODY
    DCL x INT INIT := 0;

    Inc: PROC ();
      DCL tmp INT;
      tmp := x;
      tmp := tmp + 1;
      x := tmp;
    END Inc;

    Get: PROC () RETURNS (INT);
      RESULT x;
    END Get;
  END Counter;

  DCL c Counter;
  DCL done BUFFER(2) INT;

  Worker: PROCESS ();
    DCL i INT;
    DO FOR i := 1 TO 5;
      c.Inc();
    OD;
    SEND done(1);
  END Worker;

  Checker: PROCESS ();
    DCL v INT;
    RECEIVE CASE
      (done IN v):
    ESAC;
    RECEIVE CASE
      (done IN v):
    ESAC;
    ASSERT c.Get() = 10;
  END Checker;

  START Checker();
  START Worker();
  START Worker();

  WRITELINE("llvm regions ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm regions ok
"
    );
}

#[test]
fn llvm_compiles_tasks() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-tasks");
    let package = "llvmtasks";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  SIGNAL done;
  SIGNAL inside;
  DCL gate EVENT;
  DCL c Counter;

  NEWMODE Counter = TASK BODY
    DCL x INT INIT := 0;

    Inc: PROC ();
      DCL tmp INT;
      tmp := x;
      tmp := tmp + 1;
      x := tmp;
    END Inc;

    Done: PROC ();
      SEND done;
    END Done;
  END Counter;

  Worker: PROCESS ();
    DCL i INT;
    DO FOR i := 1 TO 5;
      c.Inc();
    OD;
    c.Done();
  END Worker;

  Checker: PROCESS ();
    RECEIVE CASE (done): ESAC;
    RECEIVE CASE (done): ESAC;
    ASSERT c.x = 10;
    CONTINUE gate;
  END Checker;

  START Worker();
  START Worker();
  START Checker();
  DELAY gate;

  WRITELINE("llvm tasks ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm tasks ok
"
    );
}

#[test]
fn llvm_terminates_task_workers() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-task-terminate");
    let package = "llvmtaskterm";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  SIGNAL done;
  NEWMODE T = TASK BODY
    DCL x INT INIT := 0;
    Set: PROC (n INT);
      x := n;
      SEND done;
    END Set;
  END T;

  DCL p REF T;
  DCL got INT;
  p := ALLOCATE(T);
  p->.Set(5);
  RECEIVE CASE
    (done):
      got := 1;
  ESAC;
  ASSERT got = 1;
  ASSERT p->.x = 5;
  TERMINATE(p);
  WRITELINE("llvm task terminate ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm task terminate ok\n"
    );
}

#[test]
fn llvm_compiles_nested_processes() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-nested-processes");
    let package = "llvmnested";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL value INT INIT := 0;
  DCL inner_done EVENT;
  DCL outer_done EVENT;

  Inner: PROCESS ();
    value := 7;
    CONTINUE inner_done;
  END Inner;

  Outer: PROCESS ();
    START Inner();
    DELAY inner_done;
    value := value + 1;
    CONTINUE outer_done;
  END Outer;

  START Outer();
  DELAY outer_done;
  ASSERT value = 8;

  WRITELINE("llvm nested processes ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm nested processes ok
"
    );
}

#[test]
fn llvm_reports_deadlock() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-deadlock");
    let package = "llvmdeadlock";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  SIGNAL never;
  P: PROCESS ();
    RECEIVE CASE
      (never):
        STOP;
    ESAC;
  END P;
  START P();
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(output.status.success());
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(!run.status.success());
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("deadlock"), "stderr: {stderr}");
    assert!(stderr.contains("blocked="), "stderr: {stderr}");
    assert!(stderr.contains("receivers="), "stderr: {stderr}");
}

#[test]
fn llvm_reports_event_deadlock() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-event-deadlock");
    let package = "llvmeventdeadlock";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL ready EVENT;
  P: PROCESS ();
    DELAY ready;
  END P;
  START P();
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(output.status.success());
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(!run.status.success());
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("deadlock"), "stderr: {stderr}");
    assert!(stderr.contains("blocked="), "stderr: {stderr}");
    assert!(stderr.contains("receivers="), "stderr: {stderr}");
}

#[test]
fn llvm_virtual_time_skips_timer_delays() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-virtual-time");
    let package = "llvmvirtualtime";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL never EVENT;
  P: PROCESS ();
    AFTER SECS(30) DELAY IN
      DELAY never;
    TIMEOUT
      WRITELINE("virtual timeout");
    END;
  END P;
  START P();
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(output.status.success());
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let started = std::time::Instant::now();
    let run = std::process::Command::new(binary)
        .env("Z200C_VIRTUAL_TIME", "1")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "virtual timeout
"
    );
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "virtual time should not wait for the real timer"
    );
}

#[test]
fn llvm_process_step_limit_bounds_infinite_programs() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-step-limit");
    let package = "llvmsteplimit";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL ticks INT := 0;
  Ticker: PROCESS ();
    DO FOR EVER;
      ticks := ticks + 1;
    OD;
  END Ticker;
  START Ticker();
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(output.status.success());
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let started = std::time::Instant::now();
    let run = std::process::Command::new(binary)
        .env("Z200C_MAX_PROCESS_STEPS", "200")
        .env("Z200C_STEP_REPORT", "1")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(
        String::from_utf8_lossy(&run.stderr).contains("step limit reached"),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "step-limited run should terminate promptly"
    );
}

#[test]
fn llvm_compiles_large_array_components() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-large-array-components");
    let package = "llvmlargearray";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  SIGNAL fill_done;

  NEWMODE Table = REGION BODY
    DCL values ARRAY(1:2000) INT;
    DCL top INT INIT := 0;

    Push: PROC (value INT);
      top := top + 1;
      values(top) := value;
    END Push;

    Get: PROC (index INT) RETURNS (INT);
      RESULT values(index);
    END Get;
  END Table;

  DCL table Table;

  Fill: PROCESS ();
    DCL i INT;
    DO FOR i := 1 TO 100;
      table.Push(i);
    OD;
    SEND fill_done;
  END Fill;

  Checker: PROCESS ();
    RECEIVE CASE
      (fill_done):
        ASSERT table.Get(1) = 1;
        ASSERT table.Get(100) = 100;
        ASSERT table.top = 100;
    ESAC;
  END Checker;

  START Fill();
  START Checker();
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn llvm_compiles_task_direct_access() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-task-direct");
    let package = "llvmtaskdirect";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  SIGNAL inside;
  SIGNAL done;
  DCL gate EVENT;
  DCL c Counter;

  NEWMODE Counter = TASK BODY
    DCL x INT INIT := 0;

    Bump: PROC ();
      x := x + 1;
      SEND inside;
      SEND inside;
      DELAY gate;
      x := x + 10;
    END Bump;
  END Counter;

  Worker: PROCESS ();
    c.Bump();
  END Worker;

  Mutator: PROCESS ();
    RECEIVE CASE
      (inside):
    ESAC;
    c.x := 100;
    SEND done;
  END Mutator;

  Closer: PROCESS ();
    RECEIVE CASE
      (inside):
    ESAC;
    CONTINUE gate;
  END Closer;

  Checker: PROCESS ();
    RECEIVE CASE
      (done):
    ESAC;
    ASSERT c.x = 100;
  END Checker;

  START Worker();
  START Mutator();
  START Closer();
  START Checker();
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn llvm_compiles_process_loc_parameters() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-process-loc");
    let package = "llvmprocessloc";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL x INT INIT := 0;
  DCL done EVENT;

  Bump: PROCESS (y INT LOC);
    y := y + 1;
    CONTINUE done;
  END Bump;

  Checker: PROCESS ();
    DELAY done;
    ASSERT x = 1;
  END Checker;

  START Checker();
  START Bump(x);
  WRITELINE("llvm process loc ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm process loc ok
"
    );
}

#[test]
fn llvm_compiles_nested_modules() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-nested-modules");
    let package = "llvmnestedmodules";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  A: MODULE
    GRANT x;
    DCL x INT INIT := 1;
  END A;

  B: MODULE
    SEIZE x;
    x := 2;
  END B;

  C: MODULE
    SEIZE x;
    ASSERT x = 2;
  END C;

  BEGIN
    D: MODULE
      GRANT y;
      DCL y INT INIT := 5;
    END D;
    E: MODULE
      SEIZE y;
      ASSERT y = 5;
    END E;
  END;

  WRITELINE("llvm nested modules ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm nested modules ok
"
    );
}

#[test]
fn llvm_compiles_integer_pow() {
    if !llvm_compiler_available() {
        return;
    }
    let package = Package::new(
        "z200c-llvm-pow",
        "llvmpow",
        r#"
M: MODULE
  DCL log INT := 0;
  ASSERT 2 ** 5 = 32;
  ASSERT (-2) ** 3 = -8;
  ASSERT 0 ** 0 = 1;
  BEGIN
    ASSERT 2 ** 63 = 0;
  END
  ON (OVERFLOW):
    log := 1;
  END;
  ASSERT log = 1;
  WRITELINE("llvm pow ok");
END M;
"#,
    );
    assert_success(&package.compile_llvm());
    let run = package.run();
    assert_success(&run);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "llvm pow ok\n");
}

#[test]
fn llvm_compiles_inherited_component_modes() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-inherited-mode");
    let package = "llvminheritedmode";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
SYNMODE Base = MODULE SPEC
  GRANT Elem, Make;
  NEWMODE Elem = STRUCT(a INT);
  Make: PROC() RETURNS(INT) END Make;
END Base;

SYNMODE Base = MODULE BODY
  Make: PROC() RETURNS(INT);
    DCL temp Elem;
    temp.a := 7;
    RETURN temp.a;
  END Make;
END Base;

SYNMODE R = REGION SPEC BASED_ON Base
END R;

SYNMODE R = REGION BODY BASED_ON Base
END R;

M: MODULE
  SEIZE R;
  DCL r R;
  ASSERT r.Make() = 7;
  WRITELINE("llvm inherited mode ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm inherited mode ok
"
    );
}

#[test]
fn llvm_compiles_action_handler_scopes() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-handler-scope");
    let package = "llvmhandlerscope";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  BEGIN
    DCL outer INT INIT := 4;
    BEGIN
      DCL inner INT INIT := 2;
      CAUSE nested;
    END
    ON (nested):
      ASSERT outer + inner = 6;
    END;
  END;

  WRITELINE("llvm handler scope ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm handler scope ok
"
    );
}

#[test]
fn llvm_compiles_array_reference_elements() {
    if !llvm_compiler_available() {
        return;
    }
    let package = Package::new(
        "z200c-llvm-array-refs",
        "llvmarrayrefs",
        r#"
M: MODULE
  DCL n INT INIT := 0;
  DCL refs ARRAY(1:2) REF INT;
  DCL ptrs ARRAY(1:1) PTR;
  DCL rows ARRAY(1:1) ROW CHARS(5);

  refs(1) := ->n;
  refs(1)-> := 4;
  ASSERT n = 4;

  ptrs(1) := NULL;
  ASSERT ptrs(1) = NULL;

  rows(1) := ALLOCATE(CHARS(5), "hello");
  ASSERT rows(1)-> = "hello";
  WRITELINE("llvm array refs ok");
END M;
"#,
    );
    assert_success(&package.compile_llvm());
    let run = package.run();
    assert_success(&run);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "llvm array refs ok\n");
}

#[test]
fn llvm_compiles_array_moreta_elements() {
    if !llvm_compiler_available() {
        return;
    }
    let package = Package::new(
        "z200c-llvm-array-moreta",
        "llvmarraymoreta",
        r#"
M: MODULE
  NEWMODE S = SET(red, blue);
  NEWMODE P = MODULE BODY
    DCL value INT INIT := 0;
  END P;

  DCL sets ARRAY(1:2) S;
  DCL objs ARRAY(1:2) P;
  DCL ps ARRAY(1:2) POWERSET INT;

  sets(1) := red;
  sets(2) := blue;
  ASSERT sets(1) = red;
  ASSERT sets(2) /= red;

  objs(1).value := 5;
  objs(2).value := 7;
  ASSERT objs(1).value = 5;
  ASSERT objs(2).value = 7;

  ps(1) := [1, 3];
  ASSERT 3 IN ps(1);
  WRITELINE("llvm array moreta ok");
END M;
"#,
    );
    assert_success(&package.compile_llvm());
    let run = package.run();
    assert_success(&run);
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm array moreta ok\n"
    );
}

#[test]
fn llvm_compiles_bit_strings() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-bits");
    let package = "llvmbits";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL b BOOLS INIT := B'1010';
  DCL fixed BOOLS(4) INIT := B'1010';
  DCL varying BOOLS(4) VARYING INIT := B'10';
  DCL arr ARRAY(1:2) BOOLS(2);

  ASSERT b = B'1010';
  ASSERT fixed = b;
  ASSERT NOT B'1010' = B'0101';
  ASSERT (B'1010' AND B'1100') = B'1000';
  ASSERT (B'1010' OR B'0101') = B'1111';
  ASSERT (B'1010' XOR B'1100') = B'0110';
  ASSERT b // B'11' = B'101011';
  ASSERT B'1' < B'10';

  varying := B'1111';
  ASSERT varying = B'1111';

  arr(1) := B'00';
  arr(2) := B'11';
  ASSERT arr = [B'00', B'11'];
  WRITELINE("llvm bits ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout), "llvm bits ok\n");
}

#[test]
fn llvm_compiles_wide_text() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-wide-text");
    let package = "llvmwidtext";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL narrow TEXT(20);
  DCL wide WTEXT(20);
  DCL indexed TEXT(20) INT;
  DCL dynamic WTEXT(20) DYNAMIC;
  DCL w WTEXT(10);
  DCL n INT;

  WRITETEXT(narrow, "%C", 7);
  ASSERT narrow = "7";
  READTEXT(narrow, "%C", n);
  ASSERT n = 7;

  WRITETEXT(wide, "%C", 42);
  ASSERT wide = W'"42";
  READTEXT(wide, "%C", n);
  ASSERT n = 42;

  WRITETEXT(indexed, "%C", 3);
  ASSERT indexed = "3";

  WRITETEXT(dynamic, "%C", 9);
  ASSERT dynamic = W'"9";

  SETTEXTINDEX(w, 1);
  WRITETEXT(w, W'"x");
  ASSERT w = W'" x";
  ASSERT GETTEXTINDEX(w) = 0;
  WRITELINE("llvm wide text ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout), "llvm wide text ok\n");
}

#[test]
fn llvm_compiles_extended_bit_strings() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-big-bits");
    let package = "llvmbigbits";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a BOOLS INIT := B'1000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001';
  DCL b BOOLS INIT := B'0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001';
  ASSERT a = B'1000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001';
  ASSERT NOT NOT a = a;
  ASSERT NOT a = B'0111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111110';
  ASSERT (a AND b) = b;
  ASSERT (a OR b) = a;
  ASSERT (a XOR b) = B'1000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000';
  ASSERT B'1000000000000000000000000000000000000000000000000000000000000000000000' // B'000000000000000000000000000001' = a;
  ASSERT b < a;
  WRITELINE("llvm big bits ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout), "llvm big bits ok\n");
}

#[test]
fn llvm_compiles_utf8_text() {
    if !llvm_compiler_available() {
        return;
    }
    let package = Package::new(
        "z200c-llvm-utf8-text",
        "llvmutf8text",
        r#"
M: MODULE
  DCL w WTEXT(5);
  DCL t TEXT(5);
  DCL r WTEXT(5);
  DCL n INT;

  WRITETEXT(w, W'"héllo");
  ASSERT w = W'"héllo";
  SETTEXTINDEX(w, 1);
  WRITETEXT(w, W'"X");
  ASSERT w = W'"hXllo";
  ASSERT GETTEXTINDEX(w) = 0;

  WRITETEXT(t, "héllo");
  ASSERT t = "héllo";
  SETTEXTINDEX(t, 1);
  WRITETEXT(t, "X");
  ASSERT t = "hXllo";

  WRITETEXT(r, W'"é42");
  SETTEXTINDEX(r, 1);
  READTEXT(r, "%C", n);
  ASSERT n = 42;

  WRITELINE("llvm utf8 text ok");
END M;
"#,
    );
    assert_success(&package.compile_llvm());
    let run = package.run();
    assert_success(&run);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "llvm utf8 text ok\n");
}

#[test]
fn llvm_bounded_modes_fail_cleanly() {
    if !llvm_compiler_available() {
        return;
    }
    let cases = [
        (
            "bits",
            "M: MODULE\n  DCL s BOOLS(2) INIT := B'101';\nEND M;\n",
            "does not fit BOOLS(2)",
        ),
        (
            "fixed",
            "M: MODULE\n  DCL s CHARS(2);\n  s := \"abc\";\nEND M;\n",
            "does not fit CHARS(2)",
        ),
        (
            "varying",
            "M: MODULE\n  DCL s CHARS(2) VARYING;\n  s := \"abc\";\nEND M;\n",
            "does not fit CHARS(2) VARYING",
        ),
        (
            "wide",
            "M: MODULE\n  DCL s WCHARS(2) INIT := W'\"abc\";\nEND M;\n",
            "does not fit WCHARS(2)",
        ),
        (
            "text",
            "M: MODULE\n  DCL s TEXT(2) INIT := \"abc\";\nEND M;\n",
            "does not fit TEXT(2)",
        ),
        (
            "wtext",
            "M: MODULE\n  DCL s WTEXT(2) INIT := W'\"abc\";\nEND M;\n",
            "does not fit WTEXT(2)",
        ),
    ];
    for (name, source, expected) in cases {
        let dir = TempDir::new(&format!("z200c-llvm-bound-{name}"));
        let package = format!("llvmbound{name}");
        std::fs::write(
            dir.join("Chill.toml"),
            format!("[package]\nname = \"{package}\"\n\n[build]\nentry = \"src/main.ch\"\n"),
        )
        .unwrap();
        std::fs::write(dir.join("src/main.ch"), source).unwrap();
        let output = z200c()
            .arg("compile")
            .arg("--llvm")
            .arg(&dir)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{name} compile stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let binary = dir.join(format!("target/z200c/{package}-llvm"));
        let run = std::process::Command::new(binary).output().unwrap();
        assert!(!run.status.success(), "{name} unexpectedly succeeded");
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(stderr.contains(expected), "{name} stderr: {stderr}");
    }
}

#[test]
fn llvm_run_fail_diagnostics() {
    if !llvm_compiler_available() {
        return;
    }
    for name in [
        "array_slice_bounds",
        "association_index_range",
        "text_access_index_range",
        "text_access_read_only_write",
        "text_access_write_only_read",
        "access_read_only_write",
        "access_write_only_read",
        "float_division_zero",
        "out_param_unassigned",
        "undefined_field",
        "local_undefined",
        "partial_struct_undefined",
        "global_partial_struct_undefined",
        "global_struct_order",
        "terminate_null",
        "unhandled_cause",
    ] {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/run_fail")
            .join(format!("{name}.ch"));
        let source = std::fs::read_to_string(&fixture).unwrap();
        let expected = std::fs::read_to_string(fixture.with_extension("error")).unwrap();
        let dir = TempDir::new(&format!("z200c-llvm-run-fail-{name}"));
        let package = format!("llvmrunfail{}", name.replace('_', ""));
        std::fs::write(
            dir.join("Chill.toml"),
            format!("[package]\nname = \"{package}\"\n\n[build]\nentry = \"src/main.ch\"\n"),
        )
        .unwrap();
        std::fs::write(dir.join("src/main.ch"), source).unwrap();
        let output = z200c()
            .arg("compile")
            .arg("--llvm")
            .arg(&dir)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{name} compile stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let binary = dir.join(format!("target/z200c/{package}-llvm"));
        let run = std::process::Command::new(binary).output().unwrap();
        assert!(!run.status.success(), "{name} unexpectedly succeeded");
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(
            stderr.contains(expected.trim()),
            "{name} expected `{}`, got `{stderr}`",
            expected.trim()
        );
    }
}

#[test]
fn llvm_region_call_timeouts() {
    if !llvm_compiler_available() {
        return;
    }
    let package = Package::new(
        "z200c-llvm-region-timeout",
        "llvmregiontimeout",
        r#"
M: MODULE
  SIGNAL done;
  DCL stop INT INIT := 0;
  DCL timed_out INT INIT := 0;

  NEWMODE R = REGION BODY
    Hold: PROC ();
      CYCLE MILLISECS(1) IN
        IF stop = 1 THEN
          EXIT;
        FI;
      END;
    END Hold;

    Ping: PROC ();
    END Ping;
  END R;

  DCL r R;

  Holder: PROCESS ();
    r.Hold();
  END Holder;

  Tester: PROCESS ();
    AFTER MILLISECS(5) DELAY IN
      r.Ping();
    TIMEOUT
      stop := 1;
      timed_out := 1;
    END;
    SEND done;
  END Tester;

  Checker: PROCESS ();
    RECEIVE CASE
      (done):
    ESAC;
    ASSERT timed_out = 1;
  END Checker;

  START Holder();
  START Tester();
  START Checker();
  WRITELINE("llvm region timeout ok");
END M;
"#,
    );
    assert_success(&package.compile_llvm());
    let run = package.run_with_env("Z200C_VIRTUAL_TIME", "1");
    assert_success(&run);
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm region timeout ok\n"
    );
}

#[test]
fn llvm_main_process_stop_terminates_program() {
    if !llvm_compiler_available() {
        return;
    }
    let package = Package::new(
        "z200c-llvm-main-stop",
        "llvmmainstop",
        r#"
M: MODULE
  DCL e EVENT;
  P: PROCESS ();
    DELAY e;
  END P;
  START P();
  STOP;
  WRITELINE("after stop");
END M;
"#,
    );
    assert_success(&package.compile_llvm());
    let run = package.run_with_env("Z200C_VIRTUAL_TIME", "1");
    assert_success(&run);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "");
}

#[test]
fn llvm_out_parameters_require_definite_assignment() {
    if !llvm_compiler_available() {
        return;
    }
    let assigned = Package::new(
        "z200c-llvm-out-assigned",
        "llvmoutassigned",
        r#"
M: MODULE
  DCL value INT INIT := 1;
  P: PROC (x INT OUT);
    IF value = 1 THEN
      x := 7;
    ELSE
      x := 9;
    FI;
  END P;
  DCL result INT;
  P(result);
  ASSERT result = 7;
  WRITELINE("llvm out assigned ok");
END M;
"#,
    );
    assert_success(&assigned.compile_llvm());
    let run = assigned.run();
    assert_success(&run);
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm out assigned ok\n"
    );

    let missing = Package::new(
        "z200c-llvm-out-missing",
        "llvmoutmissing",
        r#"
M: MODULE
  DCL value INT INIT := 0;
  P: PROC (x INT OUT);
    IF value = 1 THEN
      x := 7;
    FI;
  END P;
  DCL result INT;
  P(result);
END M;
"#,
    );
    assert_success(&missing.compile_llvm());
    let run = missing.run();
    assert!(!run.status.success());
    assert!(
        String::from_utf8_lossy(&run.stderr).contains("OUT parameter `x` was not assigned"),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn llvm_reports_missing_compiler() {
    let package = Package::new(
        "z200c-llvm-missing-compiler",
        "llvmmissingcc",
        r#"
M: MODULE
  WRITELINE("never");
END M;
"#,
    );
    let output = package.compile_llvm_with_env("Z200C_LLVM_CC", "definitely-not-a-compiler");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("cannot run LLVM compiler `definitely-not-a-compiler`"),
        "stderr: {stderr}"
    );
}

#[test]
fn backend_matrix_core_language() {
    let source = r#"
M: MODULE
  NEWMODE Pair = STRUCT (left INT, right INT);
  Sum: PROC (p Pair) RETURNS (INT);
    RESULT p.left + p.right;
  END Sum;

  DCL values ARRAY(1:3) INT INIT := [1, 2, 3];
  DCL pair Pair INIT := [10, 32];
  DCL total INT INIT := 0;
  DCL i INT;

  DO FOR i := 1 TO 3;
    total := total + values(i);
  OD;
  ASSERT total = 6;
  ASSERT Sum(pair) = 42;
  ASSERT "chill" // "!" = "chill!";
  WRITELINE("matrix ok");
END M;
"#;
    for (backend, name) in [("c", "backendmatrixc"), ("llvm", "backendmatrixllvm")] {
        let package = Package::new(&format!("z200c-backend-matrix-{backend}"), name, source);
        assert_success(&package.compile_backend(backend));
        let run = if backend == "c" {
            package.run_default()
        } else {
            package.run()
        };
        assert_success(&run);
        assert_eq!(
            String::from_utf8_lossy(&run.stdout),
            "matrix ok\n",
            "backend {backend}"
        );
    }
}

#[test]
fn default_backend_is_llvm() {
    let package = Package::new(
        "z200c-default-backend",
        "defaultbackend",
        r#"
M: MODULE
  WRITELINE("default backend ok");
END M;
"#,
    );
    assert_success(&package.compile());
    let run = package.run();
    assert_success(&run);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "default backend ok\n");
}

#[test]
fn backend_selection_cli_and_manifest() {
    let source = r#"
M: MODULE
  WRITELINE("backend ok");
END M;
"#;

    let c_package = Package::new("z200c-backend-c", "backendc", source);
    assert_success(&c_package.compile_backend("c"));
    let run = c_package.run_default();
    assert_success(&run);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "backend ok\n");

    let llvm_package = Package::new("z200c-backend-llvm", "backendllvm", source);
    assert_success(&llvm_package.compile_backend("llvm"));
    let run = llvm_package.run();
    assert_success(&run);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "backend ok\n");

    let manifest_package = Package::new("z200c-backend-manifest", "backendmanifest", source);
    std::fs::write(
        manifest_package.dir.join("Chill.toml"),
        r#"
[package]
name = "backendmanifest"

[build]
entry = "src/main.ch"
backend = "llvm"
"#,
    )
    .unwrap();
    assert_success(&manifest_package.compile());
    let run = manifest_package.run();
    assert_success(&run);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "backend ok\n");
}

#[test]
fn llvm_compiles_arbitrary_length_bit_strings() {
    if !llvm_compiler_available() {
        return;
    }
    let package = Package::new(
        "z200c-llvm-arbitrary-bits",
        "llvmarbitrarybits",
        r#"
M: MODULE
  DCL a BOOLS INIT := B'100000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001';
  DCL b BOOLS INIT := B'000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001';
  ASSERT a = B'100000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001';
  ASSERT NOT NOT a = a;
  ASSERT NOT a = B'011111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111110';
  ASSERT (a AND b) = b;
  ASSERT (a OR b) = a;
  ASSERT (a XOR b) = B'100000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000';
  ASSERT B'10000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000' // B'0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001' = a;
  ASSERT b < a;
  WRITELINE("llvm arbitrary bits ok");
END M;
"#,
    );
    assert_success(&package.compile_llvm());
    let run = package.run();
    assert_success(&run);
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm arbitrary bits ok\n"
    );
}

#[test]
fn llvm_runtime_failures_include_source_locations() {
    if !llvm_compiler_available() {
        return;
    }
    let package = Package::new(
        "z200c-llvm-source-locations",
        "llvmsourcelocations",
        r#"
M: MODULE
  ASSERT FALSE;
END M;
"#,
    );
    assert_success(&package.compile_llvm());
    let run = package.run();
    assert!(!run.status.success());
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("src/main.ch:3:"), "stderr: {stderr}");
    assert!(
        stderr.contains("ASSERTFAIL: assertion failed"),
        "stderr: {stderr}"
    );
}

#[test]
fn llvm_lto_can_be_disabled() {
    if !llvm_compiler_available() {
        return;
    }
    let package = Package::new(
        "z200c-llvm-no-lto",
        "llvmnolto",
        r#"
M: MODULE
  DCL sum INT INIT := 0;
  DCL i INT;
  DO FOR i := 1 TO 1000;
    sum := (sum + i) MOD 1000000007;
  OD;
  ASSERT sum > 0;
  WRITELINE("no lto ok");
END M;
"#,
    );
    assert_success(&package.compile_llvm_with_env("Z200C_LLVM_LTO", "0"));
    let run = package.run();
    assert_success(&run);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "no lto ok\n");
}

#[test]
fn llvm_optimizer_levels() {
    if !llvm_compiler_available() {
        return;
    }
    let source = r#"
M: MODULE
  NEWMODE P = STRUCT(x INT, y INT);
  DCL values ARRAY(1:4) INT INIT := [1, 2, 3, 4];
  DCL p P INIT := [20, 22];
  DCL total INT INIT := 0;
  DCL i INT;

  DO FOR i := 1 TO 4;
    total := total + values(i);
  OD;
  ASSERT total = 10;
  ASSERT p.x + p.y = 42;
  ASSERT "opt" // "!" = "opt!";
  WRITELINE("optimizer ok");
END M;
"#;
    for (index, level) in ["-O0", "-O2"].into_iter().enumerate() {
        let package = Package::new(
            &format!("z200c-llvm-opt-{index}"),
            &format!("llvmopt{index}"),
            source,
        );
        assert_success(&package.compile_llvm_with_env("Z200C_LLVM_OPT", level));
        let run = package.run();
        assert_success(&run);
        assert_eq!(
            String::from_utf8_lossy(&run.stdout),
            "optimizer ok\n",
            "optimization level {level}"
        );
    }
}

#[test]
fn llvm_reports_process_stack_overflow() {
    if !llvm_compiler_available() {
        return;
    }
    let package = Package::new(
        "z200c-llvm-stack-overflow",
        "llvmstackoverflow",
        r#"
M: MODULE
  Recurse: PROC (n INT) RETURNS (INT);
    DCL pad ARRAY (1:64) INT;
    DCL child INT;
    pad(1) := n;
    child := Recurse(n + 1);
    RETURN (child + pad(1));
  END Recurse;

  P: PROCESS ();
    DCL ignored INT;
    ignored := Recurse(0);
  END P;

  START P();
END M;
"#,
    );
    assert_success(&package.compile_llvm());
    let run = package.run_with_env("Z200C_PROCESS_STACK", "16384");
    assert!(!run.status.success());
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("STACKOVERFLOW"), "stderr: {stderr}");
}

#[test]
fn association_read_write_attributes_follow_host_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let files = TempDir::new("z200c-assoc-permissions");
    let record = files.join("record.txt");
    std::fs::write(&record, "data\n").unwrap();
    std::fs::set_permissions(&record, std::fs::Permissions::from_mode(0o444)).unwrap();
    if std::fs::OpenOptions::new()
        .write(true)
        .open(&record)
        .is_ok()
    {
        return;
    }

    let source = format!(
        r#"
M: MODULE
  DCL a ASSOCIATION;
  ASSOCIATE(a, "{}");
  ASSERT EXISTING(a);
  ASSERT READABLE(a);
  ASSERT NOT WRITEABLE(a);
  DISSOCIATE(a);
  ASSERT NOT ISASSOCIATED(a);
END M;
"#,
        record.display()
    );
    let package = Package::new(
        "z200c-assoc-permissions-package",
        "assocpermissions",
        &source,
    );

    let interpreted = z200c().arg("run").arg(&package.dir).output().unwrap();
    assert_success(&interpreted);

    assert_success(&package.compile_llvm());
    let run = package.run();
    assert_success(&run);
}

#[test]
fn llvm_hoists_loop_allocas() {
    if !llvm_compiler_available() {
        return;
    }
    let package = Package::new(
        "z200c-llvm-loop-allocas",
        "llvmloopallocas",
        r#"
M: MODULE
  P: PROCESS ();
    DCL i INT;
    DO FOR i := 1 TO 5000;
      BEGIN
        DCL x INT;
        x := i;
        ASSERT x = i;
      END;
    OD;
  END P;

  START P();
  WRITELINE("loop allocas ok");
END M;
"#,
    );
    assert_success(&package.compile_llvm());
    let run = package.run_with_env("Z200C_PROCESS_STACK", "16384");
    assert_success(&run);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "loop allocas ok\n");
}

#[test]
fn llvm_emits_debug_line_tables() {
    if !llvm_compiler_available() {
        return;
    }
    let package = Package::new(
        "z200c-llvm-debug-lines",
        "llvmdebuglines",
        r#"
M: MODULE
  NEWMODE Cell = STRUCT (value INT, weight LONG_INT);
  NEWMODE Point = STRUCT (x INT, y INT);
  NEWMODE Boxed = STRUCT (origin Point, weight LONG_INT);
  NEWMODE Meter = MODULE BODY
    DCL reading INT;
  END Meter;
  DCL global_meter Meter;
  DCL global_marker_value INT INIT := 5;
  DCL global_array_value ARRAY (1:4) INT;
  DCL global_cell Cell;
  DCL global_box Boxed;
  DCL global_cell_array ARRAY (1:4) Cell;
  DCL global_grid ARRAY (1:2, 1:3) LONG_INT;
  DCL global_point_grid ARRAY (1:2, 1:2) Cell;
  DCL text_value TEXT(16);
  DCL set_value POWERSET CHAR;
  Probe: PROC () RETURNS (INT);
    DCL debug_marker_value INT INIT := 7;
    DCL debug_array_value ARRAY (1:4) LONG_INT;
    DCL local_cell Cell;
    DCL local_box Boxed;
    DCL local_cell_array ARRAY (1:4) Cell;
    DCL local_grid ARRAY (1:2, 1:3) LONG_INT;
    RETURN (debug_marker_value);
  END Probe;
  Add: PROC (left_marker INT, right_marker INT) RETURNS (INT);
    RETURN (left_marker + right_marker);
  END Add;
  DCL x INT INIT := 1;
  x := x + 1;
  ASSERT Probe() = 7;
  ASSERT Add(2, 3) = 5;
  ASSERT x = 2;
  WRITELINE("debug lines ok");
END M;
"#,
    );
    assert_success(&package.compile_llvm_with_env("Z200C_LLVM_DEBUG", "1"));
    let binary = package.binary();
    let debug = match Command::new("readelf")
        .arg("--debug-dump=decodedline")
        .arg(&binary)
        .output()
    {
        Ok(output) => output,
        Err(_) => return,
    };
    assert!(debug.status.success());
    let text = String::from_utf8_lossy(&debug.stdout);
    assert!(text.contains("src/main.ch"), "readelf output: {text}");
    assert!(text.contains("3"), "readelf output: {text}");

    let info = Command::new("readelf")
        .arg("--debug-dump=info")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(info.status.success());
    let info = String::from_utf8_lossy(&info.stdout);
    assert!(info.contains("module_0"), "readelf info: {info}");
    assert!(info.contains("debug_marker_value"), "readelf info: {info}");
    assert!(info.contains("global_marker_value"), "readelf info: {info}");
    assert!(info.contains("left_marker"), "readelf info: {info}");
    assert!(info.contains("debug_array_value"), "readelf info: {info}");
    assert!(info.contains("global_array_value"), "readelf info: {info}");
    assert!(info.contains("DW_TAG_variable"), "readelf info: {info}");
    assert!(info.contains("DW_TAG_array_type"), "readelf info: {info}");
    assert!(
        info.contains("DW_TAG_structure_type"),
        "readelf info: {info}"
    );
    assert!(info.contains("DW_TAG_member"), "readelf info: {info}");
    assert!(info.contains("local_cell"), "readelf info: {info}");
    assert!(info.contains("global_cell"), "readelf info: {info}");
    assert!(info.contains("local_box"), "readelf info: {info}");
    assert!(info.contains("global_box"), "readelf info: {info}");
    assert!(info.contains("Boxed"), "readelf info: {info}");
    assert!(info.contains("Point"), "readelf info: {info}");
    assert!(info.contains("global_cell_array"), "readelf info: {info}");
    assert!(info.contains("local_cell_array"), "readelf info: {info}");
    assert!(info.contains("global_grid"), "readelf info: {info}");
    assert!(info.contains("local_grid"), "readelf info: {info}");
    assert!(info.contains("global_point_grid"), "readelf info: {info}");
    assert!(info.contains("POWERSET"), "readelf info: {info}");
    assert!(info.contains("TEXT"), "readelf info: {info}");
    assert!(info.contains("Meter"), "readelf info: {info}");
    assert!(info.contains("reading"), "readelf info: {info}");
    assert!(info.contains("record_alias"), "readelf info: {info}");
    assert!(info.contains("embedded_access"), "readelf info: {info}");
    assert!(info.contains("items"), "readelf info: {info}");

    let run = package.run();
    assert_success(&run);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "debug lines ok\n");
}

#[test]
fn llvm_strips_unused_bookkeeping() {
    if !llvm_compiler_available() {
        return;
    }
    let package = Package::new(
        "z200c-llvm-cleanup-strip",
        "llvmcleanupstrip",
        r#"
M: MODULE
  Fib: PROC (x INT) RETURNS (INT);
    IF x < 2 THEN
      RETURN (x);
    FI;
    RETURN (Fib(x - 1) + Fib(x - 2));
  END Fib;
  ASSERT Fib(10) = 55;
  WRITELINE("cleanup strip ok");
END M;
"#,
    );
    assert_success(&package.compile_llvm());
    let ir = std::fs::read_to_string(package.dir.join("target/z200c/llvmcleanupstrip.ll")).unwrap();
    assert!(
        !ir.contains("call ptr @z_cleanup_mark"),
        "scalar-only program should not fence cleanups: {ir}"
    );
    assert!(
        !ir.contains("call ptr @z_handler_current"),
        "scalar-only program should not save handlers: {ir}"
    );
    let run = package.run();
    assert_success(&run);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "cleanup strip ok\n");
}

#[test]
fn llvm_avoids_redundant_integer_checks() {
    if !llvm_compiler_available() {
        return;
    }
    let package = Package::new(
        "z200c-llvm-int-checks",
        "llvmintchecks",
        r#"
M: MODULE
  DCL a INT INIT := 1;
  DCL b INT;
  b := (a + 2) MOD 1000;
  ASSERT b = 3;
  WRITELINE("int checks ok");
END M;
"#,
    );
    assert_success(&package.compile_llvm());
    let ir = std::fs::read_to_string(package.dir.join("target/z200c/llvmintchecks.ll")).unwrap();
    assert!(
        !ir.contains("@z_check_int(i64 %int_check_"),
        "value must not be range-checked twice: {ir}"
    );
    let run = package.run();
    assert_success(&run);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "int checks ok\n");
}

#[test]
fn llvm_uses_synchronous_setjmp() {
    if !llvm_compiler_available() {
        return;
    }
    let package = Package::new(
        "z200c-llvm-setjmp",
        "llvmsetjmp",
        r#"
M: MODULE
  DCL count INT INIT := 0;
  BEGIN
    CAUSE probe;
  END
  ON (probe):
    count := count + 1;
  END;
  ASSERT count = 1;
  WRITELINE("setjmp ok");
END M;
"#,
    );
    assert_success(&package.compile_llvm());
    let ir = std::fs::read_to_string(package.dir.join("target/z200c/llvmsetjmp.ll")).unwrap();
    assert!(ir.contains("@_setjmp("), "IR: {ir}");
    assert!(
        !ir.contains("@setjmp("),
        "signal-mask-saving setjmp should not be used: {ir}"
    );
    let run = package.run();
    assert_success(&run);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "setjmp ok\n");
}

#[test]
fn llvm_compiles_scalar_core() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-scalar");
    let package = "llvmscalar";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL sum INT INIT := 0;
  DCL i INT;

  Add: PROC (a INT, b INT) RETURNS (INT);
    RETURN a + b;
  END Add;

  DO FOR i := 1 TO 3;
    sum := Add(sum, i);
  OD;
  ASSERT sum = 6;
  IF sum = 6 THEN
    WRITELINE("llvm scalar ok");
  ELSE
    WRITELINE("bad");
  FI;
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm scalar ok
"
    );
}

#[test]
fn llvm_compiles_case() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-case");
    let package = "llvmcase";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL x INT INIT := 2;
  DCL found INT INIT := 0;
  DCL b BOOL INIT := TRUE;

  CASE x OF
    (1): found := 1;
    (2): found := 2;
    (3:4): found := 34;
    (ELSE): found := 99;
  ESAC;
  ASSERT found = 2;

  CASE x, b OF
    (1), (TRUE): found := 12;
    (2), (FALSE): found := 22;
    (2), (TRUE): found := 32;
    (ELSE), (ELSE): found := 99;
  ESAC;
  ASSERT found = 32;
  WRITELINE("llvm case ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm case ok
"
    );
}

#[test]
fn llvm_compiles_arrays() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-arrays");
    let package = "llvmarray";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a ARRAY(1:3) INT;
  DCL b ARRAY(1:3) INT;
  DCL c ARRAY(0:2) FLOAT;

  a := [10, 20, 30];
  b := a;
  ASSERT b(2) = 20;
  b(2) := 7;
  ASSERT a(2) = 20;
  ASSERT b(2) = 7;
  c(0) := 1.5;
  c(2) := c(0) + 0.5;
  ASSERT c(2) = 2.0;
  WRITELINE("llvm arrays ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm arrays ok
"
    );
}

#[test]
fn llvm_compiles_multidimensional_arrays() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-multidim");
    let package = "llvmmulti";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL m ARRAY(1:2, 1:3) INT;
  DCL n ARRAY(1:2, 1:3) INT;

  m := [[1, 2, 3], [4, 5, 6]];
  ASSERT m(2, 3) = 6;
  n := m;
  ASSERT n(2, 1) = 4;
  n(2, 1) := 9;
  ASSERT m(2, 1) = 4;
  ASSERT n(2, 1) = 9;
  WRITELINE("llvm multidim ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm multidim ok
"
    );
}

#[test]
fn llvm_compiles_structures() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-structs");
    let package = "llvmstruct";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE Point = STRUCT (x INT, y INT);
  NEWMODE Line = STRUCT (a Point, b Point);
  DCL p Point;
  DCL q Point;
  DCL l Line;
  DCL pts ARRAY(1:2) Point;

  F: PROC (v Point) RETURNS (INT);
    RETURN v.x + v.y;
  END F;

  G: PROC () RETURNS (Point);
    RETURN p;
  END G;

  p.x := 1;
  p.y := 2;
  q := p;
  ASSERT q.x = 1;
  q.y := 9;
  ASSERT p.y = 2;
  l.a := p;
  l.b := q;
  ASSERT l.a.x = 1;
  ASSERT l.b.y = 9;
  pts(1) := p;
  pts(2) := q;
  ASSERT pts(1).x = 1;
  ASSERT pts(2).y = 9;
  ASSERT F(p) = 3;
  q := G();
  ASSERT q.y = 2;
  WRITELINE("llvm structs ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm structs ok
"
    );
}

#[test]
fn llvm_compiles_references() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-refs");
    let package = "llvmrefs";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE Cell = STRUCT (value INT, next REF Cell);
  DCL x INT;
  DCL y INT;
  DCL a ARRAY(1:2) INT;
  DCL grid ARRAY(1:2, 1:2) Cell;
  DCL p Cell;
  DCL q Cell;
  DCL r REF INT;
  DCL rp REF Cell;
  DCL ra REF ARRAY(1:2) INT;

  Bump: PROC (v REF INT);
    v-> := v-> + 1;
  END Bump;

  Id: PROC (v REF INT) RETURNS (REF INT);
    RESULT v;
  END Id;

  r := ->x;
  r-> := 5;
  ASSERT x = 5;
  ASSERT r-> = 5;
  ASSERT r /= NULL;
  ASSERT r = ->x;
  Bump(r);
  ASSERT x = 6;
  r := Id(->y);
  r-> := 9;
  ASSERT y = 9;
  r := ->a(2);
  r-> := 4;
  ASSERT a(2) = 4;
  ra := ->a;
  ASSERT ra->(2) = 4;
  ra->(1) := 7;
  ASSERT a(1) = 7;
  rp := ->grid(2, 1);
  rp->.value := 3;
  ASSERT grid(2, 1).value = 3;

  p.value := 1;
  p.next := NULL;
  q.value := 2;
  q.next := NULL;
  p.next := ->q;
  ASSERT p.next /= NULL;
  ASSERT p.next->.value = 2;
  rp := ->p;
  rp->.next->.value := 8;
  ASSERT q.value = 8;
  ASSERT rp->.next->.value = 8;
  r := NULL;
  ASSERT r = NULL;
  WRITELINE("llvm refs ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "llvm refs ok\n");
}

#[test]
fn llvm_compiles_constant_slices() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-slices");
    let package = "llvmslice";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a ARRAY(1:5) INT;
  DCL b ARRAY(1:3) INT;
  DCL c ARRAY(1:2) INT;
  DCL p ARRAY(1:2) INT INIT := [9, 10];

  a := [10, 20, 30, 40, 50];
  b := a(2:4);
  ASSERT b(1) = 20;
  ASSERT b(3) = 40;
  c := a(2 UP 2);
  ASSERT c(2) = 30;
  a(2:3) := p;
  ASSERT a(2) = 9;
  ASSERT a(3) = 10;
  ASSERT a(4) = 40;
  a(1:2) := b(2:3);
  ASSERT a(1) = 30;
  ASSERT a(2) = 40;
  WRITELINE("llvm slices ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "llvm slices ok
"
    );
}

#[test]
fn llvm_compiles_multidimensional_slices() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-multislice");
    let package = "llvmmultislice";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE P = STRUCT (x INT, name CHARS);
  DCL a ARRAY(1:3, 1:3) INT;
  DCL b ARRAY(2:3, 2:3) INT;
  DCL c ARRAY(1:2, 2:3) INT;
  DCL d ARRAY(1:2, 1:2) INT;
  DCL names ARRAY(1:2, 1:2) CHARS;
  DCL more ARRAY(1:2, 1:2) CHARS;
  DCL p ARRAY(1:2, 1:2) P;
  DCL q ARRAY(1:2, 1:2) P;

  a := [[1, 2, 3], [4, 5, 6], [7, 8, 9]];
  b := a(2:3, 2:3);
  ASSERT b(2, 2) = 5;
  ASSERT b(2, 3) = 6;
  ASSERT b(3, 2) = 8;
  ASSERT b(3, 3) = 9;
  c := a(1:2, 2 UP 2);
  ASSERT c(1, 2) = 2;
  ASSERT c(2, 3) = 6;

  a(2:3, 2:3) := [[20, 21], [22, 23]];
  ASSERT a(2, 2) = 20;
  ASSERT a(3, 3) = 23;
  ASSERT a(1, 1) = 1;
  d := a(1:2, 1:2);
  ASSERT d(2, 2) = 20;
  a(1:2, 1:2) := d;
  ASSERT a(1, 1) = 1;

  names(1, 1) := "a"; names(1, 2) := "b";
  names(2, 1) := "c"; names(2, 2) := "d";
  more := names(1:2, 1:2);
  ASSERT more(2, 2) = "d";
  more(1, 1) := "A";
  ASSERT names(1, 1) = "a";
  names(1:2, 1:2) := more;
  ASSERT names(1, 1) = "A";

  p(1, 1).x := 1; p(1, 1).name := "one";
  p(2, 2).x := 4; p(2, 2).name := "four";
  q := p(1:2, 1:2);
  ASSERT q(2, 2).x = 4;
  ASSERT q(2, 2).name = "four";
  q(2, 2).name := "FOUR";
  ASSERT p(2, 2).name = "four";
  p(1:2, 1:2) := q;
  ASSERT p(2, 2).name = "FOUR";
  WRITELINE("llvm multislice ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary)
        .env("Z200C_RC_STATS", "1")
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        stdout.contains("llvm multislice ok") && stdout.contains("live-payloads: 0"),
        "stdout: {stdout}"
    );
}

#[test]
fn llvm_compiles_dynamic_slices() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-dynamic-slices");
    let package = "llvmdynslice";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE P = STRUCT (x INT, name CHARS);
  DCL a ARRAY (1:5) INT;
  DCL b ARRAY (1:3) INT;
  DCL c ARRAY (1:3) INT;
  DCL p ARRAY (1:3) INT INIT := [7, 8, 9];
  DCL s ARRAY (1:4) CHARS;
  DCL t ARRAY (1:3) CHARS;
  DCL u ARRAY (1:2) CHARS;
  DCL ps ARRAY (1:4) P;
  DCL pt ARRAY (1:2) P;
  DCL first INT INIT := 2;
  DCL upper INT INIT := 4;
  DCL size INT INIT := 2;

  Sum: PROC (v ARRAY (1:3) INT) RETURNS (INT);
    RETURN v(1) + v(2) + v(3);
  END Sum;

  a := [10, 20, 30, 40, 50];
  b := a(first:upper);
  ASSERT b(1) = 20;
  ASSERT b(2) = 30;
  ASSERT b(3) = 40;
  a(first:upper) := p;
  ASSERT a(2) = 7;
  ASSERT a(3) = 8;
  ASSERT a(4) = 9;
  a(first UP size) := p(2:3);
  ASSERT a(2) = 8;
  ASSERT a(3) = 9;

  c := [9, 9, 50];
  ASSERT a(3:5) = c;
  ASSERT a(3:5) /= b;
  ASSERT Sum(a(3:5)) = 68;

  s := ["a", "b", "c", "d"];
  t := s(first:upper);
  ASSERT t(1) = "b";
  ASSERT t(2) = "c";
  u(1) := "X";
  u(2) := "Y";
  s(3:4) := u;
  ASSERT s(3) = "X";
  ASSERT s(4) = "Y";
  s(3:4) := t(1:2);
  ASSERT s(3) = "b";
  ASSERT s(4) = "c";
  ASSERT s(3:4) = t(1:2);

  pt(1).x := 1;
  pt(1).name := "one";
  pt(2).x := 2;
  pt(2).name := "two";
  ps(3:4) := pt;
  ASSERT ps(3).name = "one";
  ASSERT ps(4).x = 2;
  pt(2).name := "TWO";
  ASSERT ps(4).name = "two";
  ps(3:4) := pt(1:2);
  ASSERT ps(4).name = "TWO";
  WRITELINE("llvm dynamic slices ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary)
        .env("Z200C_RC_STATS", "1")
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        stdout.contains("llvm dynamic slices ok") && stdout.contains("live-payloads: 0"),
        "stdout: {stdout}"
    );
}

#[test]
fn llvm_compiles_array_results() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-array-results");
    let package = "llvmarrayresults";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL x ARRAY (1:3) INT;
  DCL s ARRAY (1:2) CHARS;
  DCL p ARRAY (1:5) INT;

  Sum: PROC (v ARRAY (1:3) INT) RETURNS (INT);
    RETURN v(1) + v(2) + v(3);
  END Sum;

  Make: PROC () RETURNS (ARRAY (1:3) INT);
    RETURN [1, 2, 3];
  END Make;

  Twice: PROC (v ARRAY (1:3) INT) RETURNS (ARRAY (1:3) INT);
    DCL r ARRAY (1:3) INT;
    r(1) := v(1) * 2;
    r(2) := v(2) * 2;
    r(3) := v(3) * 2;
    RETURN r;
  END Twice;

  Names: PROC () RETURNS (ARRAY (1:2) CHARS);
    DCL r ARRAY (1:2) CHARS;
    r(1) := "hello";
    r(2) := "world";
    RETURN r;
  END Names;

  Slice: PROC (v ARRAY (1:5) INT) RETURNS (ARRAY (1:3) INT);
    RETURN v(2:4);
  END Slice;

  x := Make();
  ASSERT x(1) = 1;
  ASSERT x(3) = 3;
  x := Twice(x);
  ASSERT x(2) = 4;
  x := Twice(x);
  ASSERT x(3) = 12;
  s := Names();
  ASSERT s(1) = "hello";
  ASSERT s(2) = "world";
  ASSERT Sum([1, 2, 3]) = 6;
  p := [9, 8, 7, 6, 5];
  x := Slice(p);
  ASSERT x(1) = 8;
  ASSERT x(3) = 6;
  x := Twice(Slice(p));
  ASSERT x(2) = 14;
  WRITELINE("llvm array results ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary)
        .env("Z200C_RC_STATS", "1")
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        stdout.contains("llvm array results ok") && stdout.contains("live-payloads: 0"),
        "stdout: {stdout}"
    );
}

#[test]
fn llvm_array_bounds_fail_cleanly() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-array-bounds");
    let package = "llvmarraybounds";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a ARRAY(1:2) INT;
  a(3) := 1;
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(output.status.success());
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(!run.status.success());
    assert!(
        String::from_utf8_lossy(&run.stderr).contains("RANGEFAIL: array index out of bounds"),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn llvm_compiles_strings() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-strings");
    let package = "llvmstrings";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL s CHARS;
  DCL t CHARS;
  DCL a ARRAY(1:2) CHARS;

  Join: PROC (x CHARS, y CHARS) RETURNS (CHARS);
    RETURN x // y;
  END Join;

  s := "hello";
  t := s // " world";
  ASSERT t = "hello world";
  ASSERT t > "abc";
  ASSERT t /= "other";
  t //:= "!";
  ASSERT t = "hello world!";
  ASSERT Join("a", "b") = "ab";
  a := ["x", "y"];
  ASSERT a(2) = "y";
  WRITELINE(t);
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "hello world!
"
    );
}

#[test]
fn llvm_reclaims_struct_string_ownership() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-struct-strings");
    let package = "llvmstructstrings";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE Rec = STRUCT (name CHARS, age INT, tag CHARS);
  NEWMODE Pair = STRUCT (a Rec, b Rec);
  DCL r Rec;
  DCL s Rec;
  DCL p Pair;
  DCL arr ARRAY(1:2) Rec;
  DCL rp REF Rec;

  r.name := "alice" // "!";
  r.age := 30;
  r.tag := "x";
  ASSERT r.name = "alice!";
  ASSERT r.tag = "x";

  s := r;
  ASSERT s.name = "alice!";
  s.name := "bob";
  ASSERT s.name = "bob";
  ASSERT r.name = "alice!";
  r.name := "carol";
  ASSERT s.name = "bob";
  ASSERT r.name = "carol";

  p.a := r;
  p.b := s;
  ASSERT p.a.name = "carol";
  ASSERT p.b.name = "bob";
  p.a.name := "dave";
  ASSERT r.name = "carol";

  arr(1) := r;
  arr(2) := s;
  ASSERT arr(1).name = "carol";
  ASSERT arr(2).name = "bob";
  arr(1).name := "eve";
  ASSERT r.name = "carol";
  ASSERT arr(1).name = "eve";

  rp := ->r;
  ASSERT rp->.name = "carol";
  rp->.name := "frank";
  ASSERT r.name = "frank";
  WRITELINE("llvm struct strings ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary)
        .env("Z200C_RC_STATS", "1")
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        stdout.contains("llvm struct strings ok") && stdout.contains("live-payloads: 0"),
        "stdout: {stdout}"
    );
}

#[test]
fn llvm_struct_procedure_ownership() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-struct-proc");
    let package = "llvmstructproc";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE Rec = STRUCT (name CHARS, x INT);
  DCL a Rec;
  DCL b Rec;

  Make: PROC (n CHARS) RETURNS (Rec);
    DCL r Rec;
    r.name := n // "!";
    r.x := 7;
    RETURN r;
  END Make;

  Show: PROC (v Rec) RETURNS (INT);
    RETURN v.x;
  END Show;

  Rename: PROC (v Rec) RETURNS (Rec);
    DCL r Rec;
    r := v;
    r.name := v.name // "-renamed";
    RETURN r;
  END Rename;

  a := Make("a");
  ASSERT a.name = "a!";
  ASSERT a.x = 7;
  ASSERT Show(a) = 7;
  b := Rename(a);
  ASSERT b.name = "a!-renamed";
  ASSERT b.x = 7;
  ASSERT a.name = "a!";
  b.name := "b";
  ASSERT a.name = "a!";
  a := Make("x");
  ASSERT a.name = "x!";
  ASSERT b.name = "b";
  WRITELINE("llvm struct proc ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary)
        .env("Z200C_RC_STATS", "1")
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        stdout.contains("llvm struct proc ok") && stdout.contains("live-payloads: 0"),
        "stdout: {stdout}"
    );
}

#[test]
fn llvm_parameter_passing_modes() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-passing");
    let package = "llvmpassing";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE Rec = STRUCT (name CHARS, x INT);
  DCL a INT INIT := 10;
  DCL b INT;
  DCL c INT INIT := 1;
  DCL s CHARS INIT := "hi";
  DCL t CHARS;
  DCL r Rec;
  DCL arr ARRAY(1:3) INT;
  DCL idx INT INIT := 2;

  Inc: PROC (x INT INOUT);
    x := x + 1;
  END Inc;

  Assign: PROC (x INT OUT);
    DCL v INT;
    v := 42;
    x := v;
  END Assign;

  Bump: PROC (x INT LOC);
    x := x + 5;
  END Bump;

  Swap: PROC (x INT INOUT, y INT INOUT);
    DCL tmp INT;
    tmp := x;
    x := y;
    y := tmp;
  END Swap;

  StrAssign: PROC (x CHARS OUT);
    x := "out";
  END StrAssign;

  StrAppend: PROC (x CHARS INOUT);
    x := x // "!";
  END StrAppend;

  StrLoc: PROC (x CHARS LOC);
    x := "loc";
  END StrLoc;

  Fill: PROC (v Rec OUT);
    v.name := "filled";
    v.x := 9;
  END Fill;

  Rename: PROC (v Rec INOUT);
    v.name := v.name // "-io";
  END Rename;

  RenameLoc: PROC (v Rec LOC);
    v.name := v.name // "-loc";
  END RenameLoc;

  Zero: PROC (v ARRAY(1:3) INT OUT);
    v(1) := 0;
    v(2) := 0;
    v(3) := 0;
  END Zero;

  SetOne: PROC (v ARRAY(1:3) INT INOUT, i INT LOC);
    v(i) := 1;
  END SetOne;

  Inc(a);
  ASSERT a = 11;
  Assign(b);
  ASSERT b = 42;
  Bump(c);
  ASSERT c = 6;
  Swap(a, c);
  ASSERT a = 6;
  ASSERT c = 11;

  StrAssign(t);
  ASSERT t = "out";
  StrAppend(s);
  ASSERT s = "hi!";
  StrAppend(t);
  ASSERT t = "out!";
  StrLoc(t);
  ASSERT t = "loc";

  r.name := "r";
  r.x := 1;
  Fill(r);
  ASSERT r.name = "filled";
  ASSERT r.x = 9;
  Rename(r);
  ASSERT r.name = "filled-io";
  RenameLoc(r);
  ASSERT r.name = "filled-io-loc";

  arr(1) := 7;
  arr(2) := 8;
  arr(3) := 9;
  Zero(arr);
  ASSERT arr(2) = 0;
  arr(2) := 5;
  SetOne(arr, idx);
  ASSERT arr(2) = 1;
  ASSERT arr(1) = 0;
  WRITELINE("llvm parameter passing ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary)
        .env("Z200C_RC_STATS", "1")
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        stdout.contains("llvm parameter passing ok") && stdout.contains("live-payloads: 0"),
        "stdout: {stdout}"
    );
}

#[test]
fn llvm_aggregate_equality_and_arrays_of_structs() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-aggregates");
    let package = "llvmaggregates";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE P = STRUCT (x INT, name CHARS);
  DCL a ARRAY(1:2) P;
  DCL b ARRAY(1:2) P;
  DCL p P;
  DCL q P;

  p.x := 1;
  p.name := "one";
  q.x := 1;
  q.name := "one";
  ASSERT p = q;
  q.name := "two";
  ASSERT p /= q;
  q := p;
  ASSERT p = q;

  a(1) := p;
  a(2) := q;
  ASSERT a(1) = p;
  b := a;
  ASSERT b = a;
  ASSERT b(2).name = "one";
  b(1).name := "changed";
  ASSERT a(1).name = "one";
  ASSERT b(1).name = "changed";
  ASSERT b /= a;
  ASSERT a /= b(1:2);
  a(1).name := "changed";
  ASSERT a = b;
  ASSERT a = b(1:2);
  WRITELINE("llvm aggregates ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary)
        .env("Z200C_RC_STATS", "1")
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        stdout.contains("llvm aggregates ok") && stdout.contains("live-payloads: 0"),
        "stdout: {stdout}"
    );
}

#[test]
fn llvm_reclaims_string_ownership() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-string-rc");
    let package = "llvmstringrc";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL i INT;
  DCL global CHARS INIT := "g";
  DCL globals ARRAY(1:2) CHARS;

  Join: PROC (x CHARS) RETURNS (CHARS);
    DCL y CHARS;
    y := x // "!";
    RETURN y;
  END Join;

  global := global // "lobal";
  globals(1) := global;
  globals(2) := Join(global);

  DO FOR i := 1 TO 20;
    BEGIN
      DCL s CHARS;
      DCL t CHARS;
      DCL a ARRAY(1:2) CHARS;
      s := "a";
      t := Join(s);
      ASSERT t = "a!";
      t //:= "?";
      ASSERT t = "a!?";
      a(1) := s // "1";
      a(2) := t;
      ASSERT a(1) = "a1";
    END;
  OD;
  ASSERT globals(2) = "global!";
  WRITELINE("llvm string rc ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary)
        .env("Z200C_RC_STATS", "1")
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        stdout.contains("llvm string rc ok") && stdout.contains("live-payloads: 0"),
        "stdout: {stdout}"
    );
}

#[test]
fn llvm_exit_cleanup_reclaims_strings() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-exit-cleanup");
    let package = "llvmexitcleanup";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL i INT;
  Outer: DO FOR i := 1 TO 5;
    BEGIN
      DCL s CHARS;
      DCL t CHARS;
      s := "a" // "b";
      t := s // "c";
      EXIT Outer;
    END;
  OD;
  DO FOR i := 1 TO 5;
    BEGIN
      DCL s2 CHARS;
      s2 := "c" // "d";
      IF i = 2 THEN
        EXIT;
      FI;
    END;
  OD;
  WRITELINE("llvm exit rc ok");
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let run = std::process::Command::new(binary)
        .env("Z200C_RC_STATS", "1")
        .output()
        .unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        stdout.contains("llvm exit rc ok") && stdout.contains("live-payloads: 0"),
        "stdout: {stdout}"
    );
}

#[test]
fn llvm_readline() {
    if !llvm_compiler_available() {
        return;
    }
    use std::io::Write as _;
    let dir = TempDir::new("z200c-llvm-readline");
    let package = "llvmreadline";
    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL s CHARS;
  s := READLINE();
  ASSERT s = "hello";
  WRITELINE(s);
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(output.status.success());
    let binary = dir.join(format!("target/z200c/{package}-llvm"));
    let mut child = std::process::Command::new(binary)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(
            b"hello
",
        )
        .unwrap();
    let run = child.wait_with_output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "hello
"
    );
}

#[test]
fn llvm_runtime_checks_fail_cleanly() {
    if !llvm_compiler_available() {
        return;
    }
    let cases = [
        (
            "divzero",
            r#"
M: MODULE
  DCL x INT INIT := 1;
  DCL y INT INIT := 0;
  x := x / y;
END M;
"#,
            "OVERFLOW: division by zero",
        ),
        (
            "overflow",
            r#"
M: MODULE
  DCL x LONG_INT INIT := 9223372036854775807;
  x := x + 1;
END M;
"#,
            "OVERFLOW: integer overflow",
        ),
        (
            "assert",
            r#"
M: MODULE
  ASSERT 1 = 2;
END M;
"#,
            "ASSERTFAIL: assertion failed",
        ),
    ];
    for (name, source, expected) in cases {
        let dir = TempDir::new(&format!("z200c-llvm-{name}"));
        let package = format!("llvmrt{name}");
        std::fs::write(
            dir.join("Chill.toml"),
            format!(
                r#"
[package]
name = "{package}"

[build]
entry = "src/main.ch"
"#
            ),
        )
        .unwrap();
        std::fs::write(dir.join("src/main.ch"), source).unwrap();
        let output = z200c()
            .arg("compile")
            .arg("--llvm")
            .arg(&dir)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{name}: compile failed
stdout: {}
stderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let binary = dir.join(format!("target/z200c/{package}-llvm"));
        let run = std::process::Command::new(binary).output().unwrap();
        assert!(
            !run.status.success(),
            "llvm run `{name}` unexpectedly succeeded"
        );
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(stderr.contains(expected), "{name}: stderr: {stderr}");
    }
}

#[test]
fn llvm_reports_unsupported_constructs() {
    if !llvm_compiler_available() {
        return;
    }
    let dir = TempDir::new("z200c-llvm-unsupported");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "llvmunsupported"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  NEWMODE S = STRUCT(x INT);
  DCL s S;
  s.x +:= 1;
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--llvm")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("not supported"), "stderr: {stderr}");
}

#[test]
fn native_backend_rejects_unsupported_arrays() {
    let dir = TempDir::new("z200c-native-array");
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nativearray"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL values ARRAY(1:2) REF INT;
END M;
"#,
    )
    .unwrap();
    let output = z200c()
        .arg("compile")
        .arg("--backend=c")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("not supported") || stderr.contains("unsupported mode"),
        "stderr: {stderr}"
    );
}

#[test]
fn run_directory_dependency_succeeds() {
    let output = z200c().arg("run").arg(example("app")).output().unwrap();

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn grant_writes_grant_file() {
    let _guard = example_grant_lock().lock().unwrap();
    let output = z200c()
        .arg("grant")
        .arg(example("modules"))
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let path = format!(
        "{}/examples/modules/target/z200c/modules.grt.toml",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains("name = \"Bump\""));
    assert!(text.contains("name = \"value\""));
    assert!(text.contains("mode = \"INT\""));
}

#[test]
fn checks_against_dependency_grant_file() {
    let dir = TempDir::new("z200c-dep");
    std::fs::create_dir_all(dir.join("src")).unwrap();

    std::fs::write(
        dir.join("lib.grt.toml"),
        r#"
schema = 1
package = "lib"

[[exports]]
name = "x"
kind = "variable"
mode = "INT"

[[exports]]
name = "F"
kind = "procedure"
result = "INT"
"#,
    )
    .unwrap();

    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "client"

[build]
entry = "src/main.ch"

[dependencies]
lib = "lib.grt.toml"
"#,
    )
    .unwrap();

    std::fs::write(
        dir.join("src/main.ch"),
        r#"
Client: MODULE
  SEIZE x, F;
  ASSERT x = 1;
  ASSERT F() = 2;
END Client;
"#,
    )
    .unwrap();

    let output = z200c().arg("check").arg(&dir).output().unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let run = z200c().arg("run").arg(&dir).output().unwrap();
    assert_eq!(run.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&run.stderr).contains("not linked"));
}

#[test]
fn run_allows_unused_dependency() {
    let dir = TempDir::new("z200c-unused-dep");
    std::fs::create_dir_all(dir.join("src")).unwrap();

    std::fs::write(
        dir.join("lib.grt.toml"),
        r#"
schema = 1
package = "lib"

[[exports]]
name = "unused"
kind = "variable"
mode = "INT"
"#,
    )
    .unwrap();

    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "client"

[build]
entry = "src/main.ch"

[dependencies]
lib = "lib.grt.toml"
"#,
    )
    .unwrap();

    std::fs::write(
        dir.join("src/main.ch"),
        r#"
Client: MODULE
  ASSERT TRUE;
END Client;
"#,
    )
    .unwrap();

    let output = z200c().arg("run").arg(&dir).output().unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn check_reports_multiple_semantic_errors() {
    let dir = TempDir::new("z200c-multi");
    std::fs::create_dir_all(dir.join("src")).unwrap();

    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "multi"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();

    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL a SHORT_INT;
  DCL b LONG_INT;
  a := b;
  a := b;
END M;
"#,
    )
    .unwrap();

    let output = z200c().arg("check").arg(&dir).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(stderr.matches("error[E0404]").count(), 2);
}

#[test]
fn run_links_grant_file_with_source_metadata() {
    let grant = z200c()
        .arg("grant")
        .arg(example("liblocal"))
        .output()
        .unwrap();
    assert!(
        grant.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&grant.stdout),
        String::from_utf8_lossy(&grant.stderr)
    );

    let grant_path = format!(
        "{}/examples/liblocal/target/z200c/liblocal.grt.toml",
        env!("CARGO_MANIFEST_DIR")
    );

    let dir = TempDir::new("z200c-grant-run");
    std::fs::create_dir_all(dir.join("src")).unwrap();

    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "client"

[build]
entry = "src/main.ch"

[dependencies]
liblocal = "{grant_path}"
"#
        ),
    )
    .unwrap();

    std::fs::write(
        dir.join("src/main.ch"),
        r#"
Client: MODULE
  SEIZE value;
  ASSERT value = 10;
END Client;
"#,
    )
    .unwrap();

    let output = z200c().arg("run").arg(&dir).output().unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn check_resolves_qualified_grant_exports() {
    let _guard = example_grant_lock().lock().unwrap();
    let grant = z200c()
        .arg("grant")
        .arg(example("modules"))
        .output()
        .unwrap();
    assert!(
        grant.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&grant.stdout),
        String::from_utf8_lossy(&grant.stderr)
    );

    let grant_path = format!(
        "{}/examples/modules/target/z200c/modules.grt.toml",
        env!("CARGO_MANIFEST_DIR")
    );

    let dir = TempDir::new("z200c-grant-qualified");
    std::fs::create_dir_all(dir.join("src")).unwrap();

    std::fs::write(
        dir.join("Chill.toml"),
        format!(
            r#"
[package]
name = "client"

[build]
entry = "src/main.ch"

[dependencies]
modules = "{grant_path}"
"#
        ),
    )
    .unwrap();

    std::fs::write(
        dir.join("src/main.ch"),
        r#"
Client: MODULE
  SEIZE Counter!value;
  ASSERT value = 40;
END Client;
"#,
    )
    .unwrap();

    let output = z200c().arg("check").arg(&dir).output().unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn duplicate_module_names_across_packages_are_allowed() {
    let base = TempDir::new("z200c-packages");

    for (name, variable, value) in [("one", "a", 1), ("two", "b", 2)] {
        let dir = base.join(name);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("Chill.toml"),
            format!(
                r#"
[package]
name = "{name}"

[build]
entry = "src/main.ch"
"#
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("src/main.ch"),
            format!(
                r#"
Library: MODULE
  GRANT {variable};
  DCL {variable} INT INIT := {value};
END Library;
"#
            ),
        )
        .unwrap();
    }

    let client = base.join("client");
    std::fs::create_dir_all(client.join("src")).unwrap();
    std::fs::write(
        client.join("Chill.toml"),
        r#"
[package]
name = "client"

[build]
entry = "src/main.ch"

[dependencies]
one = "../one"
two = "../two"
"#,
    )
    .unwrap();
    std::fs::write(
        client.join("src/main.ch"),
        r#"
Client: MODULE
  SEIZE a, b;
  ASSERT a = 1;
  ASSERT b = 2;
END Client;
"#,
    )
    .unwrap();

    let output = z200c().arg("run").arg(&client).output().unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn runs_with_structure_mode_from_grant_file() {
    let base = TempDir::new("z200c-struct-grant");
    let lib = base.join("libstruct");
    std::fs::create_dir_all(lib.join("src")).unwrap();

    std::fs::write(
        lib.join("Chill.toml"),
        r#"
[package]
name = "structlib"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        lib.join("src/main.ch"),
        r#"
A: MODULE
  NEWMODE S = STRUCT(x INT, hidden BOOL);
  GRANT S FORBID (hidden);
END A;
"#,
    )
    .unwrap();

    let grant = z200c().arg("grant").arg(&lib).output().unwrap();
    assert!(
        grant.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&grant.stdout),
        String::from_utf8_lossy(&grant.stderr)
    );
    let grant_path = lib.join("target/z200c/structlib.grt.toml");
    let text = std::fs::read_to_string(&grant_path).unwrap();
    assert!(text.contains("schema = 1"));
    assert!(text.contains("[[modes]]"));
    assert!(text.contains("mode = \"structlib!A!S\""));

    let client = base.join("client");
    std::fs::create_dir_all(client.join("src")).unwrap();
    std::fs::write(
        client.join("Chill.toml"),
        format!(
            r#"
[package]
name = "client"

[build]
entry = "src/main.ch"

[dependencies]
structlib = "{}"
"#,
            grant_path.display()
        ),
    )
    .unwrap();
    std::fs::write(
        client.join("src/main.ch"),
        r#"
Client: MODULE
  SEIZE S;
  DCL s S;
  s.x := 7;
  ASSERT s.x = 7;
END Client;
"#,
    )
    .unwrap();

    let output = z200c().arg("run").arg(&client).output().unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    std::fs::write(
        client.join("src/main.ch"),
        r#"
Client: MODULE
  SEIZE S;
  DCL s S;
  s.hidden := TRUE;
END Client;
"#,
    )
    .unwrap();
    let output = z200c().arg("check").arg(&client).output().unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("FORBIDden"), "stderr: {stderr}");
}

#[test]
fn cross_package_set_reference_and_moreta_components() {
    let base = TempDir::new("z200c-grant-modes");
    let lib = base.join("libmodes");
    std::fs::create_dir_all(lib.join("src")).unwrap();

    std::fs::write(
        lib.join("Chill.toml"),
        r#"
[package]
name = "libmodes"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        lib.join("src/main.ch"),
        r#"
Lib: MODULE
  GRANT S, P, shared;

  NEWMODE S = SET(low, high);

  NEWMODE P = MODULE SPEC
    GRANT value, Set;
    DCL value INT;
    Set: PROC (n INT) END;
    Reset: PROC () END;
  END P;
  NEWMODE P = MODULE BODY
    DCL value INT INIT := 2;
    Set: PROC (n INT);
      value := n;
    END Set;
    Reset: PROC ();
      value := 0;
    END Reset;
  END P;

  DCL shared S INIT := high;
END Lib;
"#,
    )
    .unwrap();

    let grant = z200c().arg("grant").arg(&lib).output().unwrap();
    assert!(
        grant.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&grant.stdout),
        String::from_utf8_lossy(&grant.stderr)
    );

    let client = base.join("client");
    std::fs::create_dir_all(client.join("src")).unwrap();
    std::fs::write(
        client.join("Chill.toml"),
        format!(
            r#"
[package]
name = "client"

[build]
entry = "src/main.ch"

[dependencies]
libmodes = "{}"
"#,
            lib.display()
        ),
    )
    .unwrap();
    std::fs::write(
        client.join("src/main.ch"),
        r#"
Client: MODULE
  SEIZE S, P, shared;
  DCL p P;
  DCL s S;
  DCL r REF P;

  p.Set(7);
  ASSERT p.value = 7;
  s := shared;
  r := NULL;
  ASSERT r = NULL;
  ASSERT s = shared;
END Client;
"#,
    )
    .unwrap();

    let output = z200c().arg("run").arg(&client).output().unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    std::fs::write(
        client.join("src/main.ch"),
        r#"
Client: MODULE
  SEIZE P;
  DCL p P;
  p.Reset();
END Client;
"#,
    )
    .unwrap();
    let output = z200c().arg("check").arg(&client).output().unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("not accessible") || stderr.contains("not public"),
        "stderr: {stderr}"
    );
}

#[test]
fn runs_single_file_script_without_manifest() {
    let dir = TempDir::new("z200c-script");
    let script = dir.join("hello.ch");
    std::fs::write(
        &script,
        r#"
Hello: MODULE
  DCL x INT INIT := 3;
  ASSERT x = 3;
END Hello;
"#,
    )
    .unwrap();
    // A sibling source must not be loaded in script mode.
    std::fs::write(dir.join("broken.ch"), "this is not CHILL").unwrap();

    let check = z200c().arg("check").arg(&script).output().unwrap();
    assert!(
        check.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );
    assert!(String::from_utf8_lossy(&check.stdout).contains("checked hello"));

    let run = z200c().arg("run").arg(&script).output().unwrap();
    assert!(
        run.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn write_and_writeline_text_io() {
    let dir = TempDir::new("z200-text-out");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("Chill.toml"), "").unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  WRITE("a");
  WRITE("b");
  WRITELINE("c");
  WRITELINE();
END M;
"#,
    )
    .unwrap();

    let output = z200c().arg("run").arg(&dir).output().unwrap();
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "abc\n\n");
}

#[test]
fn readline_text_io() {
    let dir = TempDir::new("z200-text-in");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("Chill.toml"), "").unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
M: MODULE
  DCL line CHARS;
  line := READLINE();
  ASSERT line = "hello";
END M;
"#,
    )
    .unwrap();

    let mut child = z200c()
        .arg("run")
        .arg(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.as_mut().unwrap().write_all(b"hello\n").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn minimal_manifest_defaults_name_entry_and_sources() {
    let dir = TempDir::new("z200-minimal");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("Chill.toml"), "").unwrap();
    std::fs::write(
        dir.join("src/lib.ch"),
        "Lib: MODULE\n  GRANT x;\n  DCL x INT INIT := 1;\nEND Lib;\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        "Main: MODULE\n  SEIZE x;\n  ASSERT x = 1;\nEND Main;\n",
    )
    .unwrap();

    let output = z200c().arg("run").arg(&dir).output().unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn remote_piece_must_exist() {
    let dir = TempDir::new("z200-piece-missing");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "remote"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(dir.join("src/main.ch"), "REMOTE \"pieces/missing.ch\";\n").unwrap();

    let output = z200c().arg("check").arg(&dir).output().unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("E0700"), "stderr: {stderr}");
    assert!(stderr.contains("piece file not found"), "stderr: {stderr}");
}

#[test]
fn remote_piece_is_expanded() {
    let dir = TempDir::new("z200-piece-present");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("pieces")).unwrap();
    std::fs::write(dir.join("pieces/counter.ch"), "M: MODULE END M;\n").unwrap();
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "remote"

[build]
entry = "src/main.ch"

[pieces]
counter = "pieces/counter.ch"
"#,
    )
    .unwrap();
    std::fs::write(dir.join("src/main.ch"), "REMOTE counter;\n").unwrap();

    let output = z200c().arg("check").arg(&dir).output().unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn named_remote_module_expands_and_runs() {
    let dir = TempDir::new("z200-piece-run");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("pieces")).unwrap();
    std::fs::write(
        dir.join("pieces/helper.ch"),
        r#"
Helper: MODULE
  ASSERT 1 = 1;
END Helper;
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "remote"

[build]
entry = "src/main.ch"

[pieces]
helper = "pieces/helper.ch"
"#,
    )
    .unwrap();
    std::fs::write(dir.join("src/main.ch"), "Helper: REMOTE helper;\n").unwrap();

    let output = z200c().arg("run").arg(&dir).output().unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn remote_spec_module_expands() {
    let dir = TempDir::new("z200-piece-spec");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("pieces")).unwrap();
    std::fs::write(
        dir.join("pieces/spec.ch"),
        r#"
Counter: SPEC MODULE
  GRANT value;
  DCL value INT;
END Counter;
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "remote"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
Counter: SPEC REMOTE "pieces/spec.ch";

Counter: MODULE
  DCL value INT INIT := 1;
END Counter;
"#,
    )
    .unwrap();

    let output = z200c().arg("check").arg(&dir).output().unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn nested_spec_grants_become_virtual_grants() {
    let dir = TempDir::new("z200-nested-spec");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nested"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
Outer: SPEC MODULE
  Inner: SPEC MODULE
    DCL x INT;
    GRANT x;
  END Inner;
END Outer;

Outer: MODULE
  Inner: MODULE
    DCL x INT INIT := 1;
  END Inner;
  ASSERT x = 1;
END Outer;
"#,
    )
    .unwrap();

    let output = z200c().arg("run").arg(&dir).output().unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn spec_region_pairs_with_a_region_body() {
    let dir = TempDir::new("z200-region");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "region"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
R: SPEC REGION
  GRANT x;
  DCL x INT;
END R;

R: REGION
  DCL x INT INIT := 1;
END R;

Client: MODULE
  SEIZE x;
  ASSERT x = 1;
END Client;
"#,
    )
    .unwrap();

    let output = z200c().arg("run").arg(&dir).output().unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn remote_region_expands() {
    let dir = TempDir::new("z200-region-remote");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("pieces")).unwrap();
    std::fs::write(
        dir.join("pieces/region.ch"),
        r#"
R: REGION
  DCL x INT INIT := 1;
END R;
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "region"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(dir.join("src/main.ch"), "REMOTE \"pieces/region.ch\";\n").unwrap();

    let output = z200c().arg("run").arg(&dir).output().unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn nested_spec_in_a_context_pairs_with_the_body_module() {
    let dir = TempDir::new("z200-ctx-spec");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nested"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
CONTEXT
  Inner: SPEC MODULE
    DCL x INT;
    GRANT x;
  END Inner;
FOR
Outer: MODULE
  Inner: MODULE
    DCL x INT INIT := 1;
  END Inner;
  ASSERT x = 1;
END Outer;
"#,
    )
    .unwrap();

    let output = z200c().arg("run").arg(&dir).output().unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn nested_specs_are_checked_recursively() {
    let dir = TempDir::new("z200-deep-spec");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nested"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
Outer: SPEC MODULE
  Inner: SPEC MODULE
    GRANT x;
    Deep: SPEC MODULE
      DCL x INT;
      GRANT x;
    END Deep;
  END Inner;
END Outer;

Outer: MODULE
  Inner: MODULE
    Deep: MODULE
      DCL x INT INIT := 1;
    END Deep;
  END Inner;
  ASSERT x = 1;
END Outer;
"#,
    )
    .unwrap();

    let output = z200c().arg("run").arg(&dir).output().unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn nested_spec_interface_must_match_its_body() {
    let dir = TempDir::new("z200-nested-spec-bad");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "nested"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
Outer: SPEC MODULE
  Inner: SPEC MODULE
    DCL x BOOL;
  END Inner;
END Outer;

Outer: MODULE
  Inner: MODULE
    DCL x INT;
  END Inner;
END Outer;
"#,
    )
    .unwrap();

    let output = z200c().arg("check").arg(&dir).output().unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("mode"), "stderr: {stderr}");
}

#[test]
fn remote_context_is_merged_after_the_last_context_body() {
    let dir = TempDir::new("z200-piece-ctx");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("pieces")).unwrap();
    std::fs::write(
        dir.join("pieces/ctx.ch"),
        r#"
CONTEXT
  DCL x INT;
FOR
CONTEXT
FOR
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "remote"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
A: MODULE
  GRANT x;
  DCL x INT INIT := 1;
END A;

CONTEXT REMOTE "pieces/ctx.ch"
  SEIZE x;
FOR
M: MODULE
  SEIZE x;
  ASSERT x = 1;
END M;
"#,
    )
    .unwrap();

    let output = z200c().arg("run").arg(&dir).output().unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn context_module_remote_is_desugared() {
    let dir = TempDir::new("z200-piece-ctxmod");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("pieces")).unwrap();
    std::fs::write(
        dir.join("pieces/ctx.ch"),
        r#"
CONTEXT
  DCL x INT;
FOR
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "remote"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
A: MODULE
  GRANT x;
  DCL x INT INIT := 1;
END A;

CONTEXT MODULE REMOTE "pieces/ctx.ch";
"#,
    )
    .unwrap();

    let output = z200c().arg("check").arg(&dir).output().unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn remote_context_target_must_be_a_context_list() {
    let dir = TempDir::new("z200-piece-ctxkind");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("pieces")).unwrap();
    std::fs::write(dir.join("pieces/module.ch"), "M: MODULE END M;\n").unwrap();
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "remote"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        r#"
CONTEXT REMOTE "pieces/module.ch" FOR
M: MODULE
END M;
"#,
    )
    .unwrap();

    let output = z200c().arg("check").arg(&dir).output().unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("E0700"), "stderr: {stderr}");
}

#[test]
fn remote_piece_kind_mismatch_is_reported() {
    let dir = TempDir::new("z200-piece-kind");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("pieces")).unwrap();
    std::fs::write(
        dir.join("pieces/spec.ch"),
        "Counter: SPEC MODULE END Counter;\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("Chill.toml"),
        r#"
[package]
name = "remote"

[build]
entry = "src/main.ch"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.ch"),
        "Counter: REMOTE \"pieces/spec.ch\";\n",
    )
    .unwrap();

    let output = z200c().arg("check").arg(&dir).output().unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("E0700"), "stderr: {stderr}");
    assert!(stderr.contains("not a module"), "stderr: {stderr}");
}

#[test]
fn version_prints_package_version() {
    let output = z200c().arg("--version").output().unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn unknown_command_fails() {
    let output = z200c().arg("frobnicate").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
}
