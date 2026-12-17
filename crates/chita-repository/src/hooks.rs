use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// Result of a hook execution attempt.
#[derive(Debug, Clone)]
pub struct HookRun {
    pub hook: String,
    pub path: PathBuf,
    pub status_code: Option<i32>,
}

/// Run a local repository hook if present.
///
/// Looks up `.chita/hooks/<name>` (and Windows-friendly extensions) inside the
/// repository. Missing hook is a no-op. Failures are returned as errors so the
/// caller can decide policy (post-hooks should warn, not fail the main op).
pub fn run_hook(
    repo_path: &Path,
    hook_name: &str,
    envs: &[(&str, String)],
    timeout: Duration,
) -> std::result::Result<Option<HookRun>, String> {
    let Some(program) = resolve_hook(repo_path, hook_name) else {
        return Ok(None);
    };

    let mut cmd = build_command(&program);
    cmd.current_dir(repo_path);
    cmd.env("CHITA_HOOK", hook_name);
    cmd.env("CHITA_REPO", repo_path.as_os_str());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    // detach stdio: hooks must not block on inherited pipes
    cmd.stdin(std::process::Stdio::null());
    cmd.stdout(std::process::Stdio::null());
    cmd.stderr(std::process::Stdio::null());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("no se pudo ejecutar hook '{}': {e}", program.display()))?;

    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let code = status.code();
                let run = HookRun {
                    hook: hook_name.to_string(),
                    path: program,
                    status_code: code,
                };
                if status.success() {
                    return Ok(Some(run));
                }
                return Err(format!(
                    "hook '{}' falló (exit {})",
                    hook_name,
                    code.map(|c| c.to_string()).unwrap_or_else(|| "signal".to_string())
                ));
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "hook '{}' excedió timeout de {}s",
                        hook_name,
                        timeout.as_secs()
                    ));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                let _ = child.kill();
                return Err(format!("error esperando hook '{}': {e}", hook_name));
            }
        }
    }
}

fn hooks_dir(repo_path: &Path) -> PathBuf {
    repo_path.join(".chita").join("hooks")
}

fn resolve_hook(repo_path: &Path, hook_name: &str) -> Option<PathBuf> {
    let dir = hooks_dir(repo_path);
    // exact name first
    let exact = dir.join(hook_name);
    if exact.is_file() {
        return Some(exact);
    }
    // Windows-friendly extensions
    #[cfg(windows)]
    {
        for ext in ["cmd", "bat", "exe"] {
            let p = dir.join(format!("{hook_name}.{ext}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn build_command(program: &Path) -> Command {
    #[cfg(windows)]
    {
        let ext = program
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "cmd" || ext == "bat" {
            let mut cmd = Command::new("cmd");
            cmd.arg("/C").arg(program);
            return cmd;
        }
    }
    Command::new(program)
}

/// Convenience: run a post-hook and log warning on failure. Never fails the caller.
pub fn run_post_hook_warn(repo_path: &Path, hook_name: &str, envs: &[(&str, String)]) {
    match run_hook(repo_path, hook_name, envs, Duration::from_secs(30)) {
        Ok(None) => {}
        Ok(Some(_)) => {}
        Err(err) => {
            eprintln!("warning: {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn missing_hook_is_noop() {
        let dir = tempfile::tempdir().unwrap();
        let res = run_hook(dir.path(), "post-commit", &[], Duration::from_secs(5)).unwrap();
        assert!(res.is_none());
    }

    #[test]
    fn runs_hook_with_env() {
        let dir = tempfile::tempdir().unwrap();
        let hooks = dir.path().join(".chita").join("hooks");
        fs::create_dir_all(&hooks).unwrap();
        let out = dir.path().join("out.txt");
        let script = hooks.join("post-commit.cmd");
        fs::write(
            &script,
            format!(
                "@echo off\r\necho %CHITA_HOOK%;%CHITA_REPO%;%CHITA_COMMIT%> \"{}\"\r\n",
                out.display()
            ),
        )
        .unwrap();

        let res = run_hook(
            dir.path(),
            "post-commit",
            &[("CHITA_COMMIT", "abc123".to_string())],
            Duration::from_secs(10),
        )
        .unwrap();
        assert!(res.is_some());
        let content = fs::read_to_string(out).unwrap();
        assert!(content.contains("post-commit;"));
        assert!(content.contains(";abc123"));
    }
}
