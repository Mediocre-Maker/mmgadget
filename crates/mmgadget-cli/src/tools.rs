//! Workspace root discovery, external tool resolution, and subprocess execution.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use crate::error::CliError;

/// Discovers the workspace root, respecting `--root` if explicitly provided.
pub fn resolve_workspace_root(explicit_root: Option<&Path>) -> Result<PathBuf, CliError> {
    if let Some(root) = explicit_root {
        if !root.is_dir() {
            return Err(CliError::usage(format!(
                "--root path '{}' does not exist or is not a directory",
                root.display()
            )));
        }
        return Ok(root.to_path_buf());
    }

    if let Ok(cwd) = std::env::current_dir()
        && let Some(found) = walk_up_for_gadgets(&cwd)
    {
        return Ok(found);
    }

    std::env::current_dir()
        .map_err(|e| CliError::io(format!("failed to read current working directory: {e}")))
}

fn walk_up_for_gadgets(start: &Path) -> Option<PathBuf> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        if dir.join("gadgets").is_dir() {
            return Some(dir.to_path_buf());
        }
        cur = dir.parent();
    }
    None
}

/// Captured subprocess execution result.
#[derive(Clone, Debug)]
pub struct ToolExecOutput {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub elapsed_ms: u64,
}

/// Resolves an external CLI binary (`mmcad` / `mmsim`) cleanly without hardcoding machine paths.
pub fn resolve_tool_bin(
    manifest_tool_name: &str,
    cli_override: Option<&Path>,
    env_var_name: &str,
    root: &Path,
) -> Result<PathBuf, CliError> {
    if let Some(override_path) = cli_override {
        if is_executable_file(override_path) {
            return Ok(override_path.to_path_buf());
        }
        return Err(CliError::missing_tool(
            manifest_tool_name,
            format!(
                "specified binary '{}' does not exist or is not executable",
                override_path.display()
            ),
        ));
    }

    if let Ok(env_val) = std::env::var(env_var_name)
        && !env_val.trim().is_empty()
    {
        let p = PathBuf::from(&env_val);
        if is_executable_file(&p) {
            return Ok(p);
        }
        return Err(CliError::missing_tool(
            manifest_tool_name,
            format!(
                "environment override {env_var_name}='{}' does not exist or is not executable",
                p.display()
            ),
        ));
    }

    let candidate_names = executable_names(manifest_tool_name);

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in &candidate_names {
                let candidate = dir.join(name);
                if is_executable_file(&candidate) {
                    return Ok(candidate);
                }
            }
        }
    }

    // Sibling build paths relative to workspace root: ../<tool>/target/{release,debug}/<tool>
    if let Some(parent) = root.parent() {
        for profile in ["release", "debug"] {
            for name in &candidate_names {
                let candidate = parent
                    .join(manifest_tool_name)
                    .join("target")
                    .join(profile)
                    .join(name);
                if is_executable_file(&candidate) {
                    return Ok(candidate);
                }
            }
        }
    }

    Err(CliError::missing_tool(
        manifest_tool_name,
        format!(
            "required tool '{manifest_tool_name}' not found (checked CLI flag, {env_var_name}, PATH, and sibling build paths)"
        ),
    ))
}

fn executable_names(base: &str) -> Vec<String> {
    #[cfg(windows)]
    {
        if base.ends_with(".exe") {
            vec![base.to_owned()]
        } else {
            vec![format!("{base}.exe"), base.to_owned()]
        }
    }
    #[cfg(not(windows))]
    {
        vec![base.to_owned()]
    }
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        (meta.permissions().mode() & 0o111) != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Runs a subprocess capturing stdout/stderr separately and optionally writing stdin.
pub fn run_tool_command(
    bin: &Path,
    args: &[String],
    stdin_bytes: Option<&[u8]>,
) -> Result<ToolExecOutput, CliError> {
    let tool_label = bin
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("tool")
        .to_owned();

    let start = Instant::now();
    let mut cmd = Command::new(bin);
    cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    if stdin_bytes.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }

    let mut child = cmd.spawn().map_err(|e| {
        CliError::tool_runtime(
            &tool_label,
            format!("failed to execute '{}': {e}", bin.display()),
            None,
        )
    })?;

    if let Some(payload) = stdin_bytes
        && let Some(mut stdin_pipe) = child.stdin.take()
    {
        if let Err(e) = stdin_pipe.write_all(payload)
            && e.kind() != std::io::ErrorKind::BrokenPipe
        {
            return Err(CliError::tool_runtime(
                &tool_label,
                format!("failed writing stdin to '{}': {e}", bin.display()),
                None,
            ));
        }
        drop(stdin_pipe);
    }

    let output = child.wait_with_output().map_err(|e| {
        CliError::tool_runtime(
            &tool_label,
            format!("failed waiting for '{}': {e}", bin.display()),
            None,
        )
    })?;

    let elapsed_ms = start.elapsed().as_millis() as u64;
    let exit_code = output.status.code().unwrap_or(1);
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();

    Ok(ToolExecOutput {
        exit_code,
        stdout,
        stderr,
    elapsed_ms,
    })
}
