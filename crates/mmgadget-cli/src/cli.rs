//! Command-line parsing and dispatch for `mmgadget`.

use std::path::PathBuf;

use crate::error::{EXIT_OK, LICENSE_ID, REPO_URL, TOOL_NAME, TOOL_VERSION, CliError, CliOutcome};
use crate::json::JsonObject;
use crate::ops::{NewOptions, PackOptions, VerifyOptions, op_info, op_list, op_new, op_pack, op_verify};
use crate::schema::build_schema_json;
use crate::tools::resolve_workspace_root;

#[derive(Clone, Debug, Default)]
struct GlobalOpts {
    json: bool,
    help: bool,
    version: bool,
    root: Option<PathBuf>,
    mmcad_bin: Option<PathBuf>,
    mmsim_bin: Option<PathBuf>,
}

/// Executes `mmgadget` from CLI arguments (excluding argv[0]) and returns an exit-ready outcome.
pub fn run_cli(args: &[String]) -> CliOutcome {
    let json_mode = args.iter().any(|a| a == "--json");
    match dispatch(args, json_mode) {
        Ok(outcome) => outcome,
        Err(err) => {
            let stdout = if json_mode {
                err.to_json_value().to_compact_string()
            } else {
                String::new()
            };
            let stderr = if json_mode {
                String::new()
            } else {
                format!("error: {}", err.message)
            };
            CliOutcome {
                exit_code: err.exit_code,
                stdout,
                stderr,
            }
        }
    }
}

fn dispatch(args: &[String], json_mode: bool) -> Result<CliOutcome, CliError> {
    let mut globals = GlobalOpts {
        json: json_mode,
        ..GlobalOpts::default()
    };
    let mut rest = Vec::new();

    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        let (flag, inline) = split_flag(arg);
        match flag {
            "--json" => {
                if inline.is_some() {
                    return Err(CliError::usage("flag '--json' does not take a value"));
                }
                globals.json = true;
            }
            "--help" | "-h" => {
                if inline.is_some() {
                    return Err(CliError::usage(format!("flag '{flag}' does not take a value")));
                }
                globals.help = true;
            }
            "--version" | "-V" => {
                if inline.is_some() {
                    return Err(CliError::usage(format!("flag '{flag}' does not take a value")));
                }
                globals.version = true;
            }
            "--root" => {
                let val = take_flag_value(flag, inline, args, &mut i)?;
                globals.root = Some(PathBuf::from(val));
            }
            "--mmcad-bin" => {
                let val = take_flag_value(flag, inline, args, &mut i)?;
                globals.mmcad_bin = Some(PathBuf::from(val));
            }
            "--mmsim-bin" => {
                let val = take_flag_value(flag, inline, args, &mut i)?;
                globals.mmsim_bin = Some(PathBuf::from(val));
            }
            _ => rest.push(args[i].clone()),
        }
        i += 1;
    }

    if globals.help {
        return Ok(help_outcome(globals.json));
    }

    if rest.is_empty() {
        if globals.version {
            return Ok(version_outcome(globals.json));
        }
        return Err(CliError::usage(
            "missing subcommand (expected one of: list, info, new, schema, verify, pack, version; pass --help for usage)",
        ));
    }

    let subcmd = rest[0].as_str();
    let tail = &rest[1..];

    match subcmd {
        "help" => Ok(help_outcome(globals.json)),
        "version" => {
            expect_no_args("version", tail)?;
            Ok(version_outcome(globals.json))
        }
        "schema" => {
            expect_no_args("schema", tail)?;
            let payload = build_schema_json();
            let stdout = if globals.json {
                payload.to_compact_string()
            } else {
                payload.to_pretty_string()
            };
            Ok(CliOutcome {
                exit_code: EXIT_OK,
                stdout,
                stderr: String::new(),
            })
        }
        "list" => {
            expect_no_args("list", tail)?;
            let root = resolve_workspace_root(globals.root.as_deref())?;
            op_list(&root, globals.json)
        }
        "info" => {
            let name = parse_single_name("info", tail)?;
            let root = resolve_workspace_root(globals.root.as_deref())?;
            op_info(&root, &name, globals.json)
        }
        "new" => {
            let opts = parse_new_args(tail)?;
            let root = resolve_workspace_root(globals.root.as_deref())?;
            op_new(&root, &opts, globals.json)
        }
        "verify" => {
            let opts = parse_verify_args(tail, &globals)?;
            let root = resolve_workspace_root(globals.root.as_deref())?;
            op_verify(&root, &opts, globals.json)
        }
        "pack" => {
            let opts = parse_pack_args(tail, &globals)?;
            let root = resolve_workspace_root(globals.root.as_deref())?;
            op_pack(&root, &opts, globals.json)
        }
        other if other.starts_with('-') => Err(CliError::usage(format!(
            "unknown global flag '{other}'"
        ))),
        other => Err(CliError::usage(format!(
            "unknown subcommand '{other}' (expected one of: list, info, new, schema, verify, pack, version)"
        ))),
    }
}

fn help_outcome(json_mode: bool) -> CliOutcome {
    let text = "\
mmgadget — Agent-first CLI for Mediocre Maker gadgets, manifests, CAD/DFM checks, and digital twins

USAGE:
  mmgadget [GLOBAL FLAGS] <SUBCOMMAND> [ARGS]

SUBCOMMANDS:
  list                          Discover gadgets under <root>/gadgets/
  info <name>                   Inspect resolved gadget.toml manifest and artifacts
  new <name> [OPTIONS]          Scaffold a new gadget directory
  schema                        Emit machine-readable CLI and manifest JSON schema
  verify <name> [OPTIONS]       Run 3-stage verification (manifest -> mmcad -> mmsim)
  pack <name> --out <dir>       Bundle verified artifacts, CAD exports, telemetry, and SHA256SUMS
  version                       Show version and license information

GLOBAL FLAGS:
  --json                        Emit exactly one compact JSON object on stdout
  --root <dir>                  Override workspace root directory
  --mmcad-bin <path>            Override mmcad binary path (or MMCAD_BIN env)
  --mmsim-bin <path>            Override mmsim binary path (or MMSIM_BIN env)
  -h, --help                    Show this help message
  -V, --version                 Show version";

    let stdout = if json_mode {
        JsonObject::new()
            .field("ok", true)
            .field("exit_code", EXIT_OK)
            .field("tool", TOOL_NAME)
            .field("version", TOOL_VERSION)
            .field("usage", text)
            .build()
            .to_compact_string()
    } else {
        text.to_owned()
    };

    CliOutcome {
        exit_code: EXIT_OK,
        stdout,
        stderr: String::new(),
    }
}

fn version_outcome(json_mode: bool) -> CliOutcome {
    let stdout = if json_mode {
        JsonObject::new()
            .field("ok", true)
            .field("exit_code", EXIT_OK)
            .field("tool", TOOL_NAME)
            .field("version", TOOL_VERSION)
            .field("license", LICENSE_ID)
            .field("repository", REPO_URL)
            .build()
            .to_compact_string()
    } else {
        format!("{TOOL_NAME} {TOOL_VERSION} ({LICENSE_ID}) - {REPO_URL}")
    };
    CliOutcome {
        exit_code: EXIT_OK,
        stdout,
        stderr: String::new(),
    }
}

fn expect_no_args(cmd: &str, tail: &[String]) -> Result<(), CliError> {
    if let Some(arg) = tail.first() {
        return Err(CliError::usage(format!(
            "unexpected argument '{arg}' for `mmgadget {cmd}`"
        )));
    }
    Ok(())
}

fn parse_single_name(cmd: &str, tail: &[String]) -> Result<String, CliError> {
    let mut name: Option<String> = None;
    for arg in tail {
        if arg.starts_with('-') {
            return Err(CliError::usage(format!(
                "unknown flag '{arg}' for `mmgadget {cmd}`"
            )));
        }
        if name.is_some() {
            return Err(CliError::usage(format!(
                "unexpected positional argument '{arg}' for `mmgadget {cmd} <name>`"
            )));
        }
        name = Some(arg.clone());
    }
    name.ok_or_else(|| {
        CliError::usage(format!(
            "missing required <name> argument for `mmgadget {cmd} <name>`"
        ))
    })
}

fn parse_new_args(tail: &[String]) -> Result<NewOptions, CliError> {
    let mut name: Option<String> = None;
    let mut summary: Option<String> = None;
    let mut with_cad = true;
    let mut saw_cad = false;
    let mut saw_no_cad = false;
    let mut sim_target: Option<String> = None;
    let mut force = false;

    let mut i = 0usize;
    while i < tail.len() {
        let arg = tail[i].as_str();
        let (flag, inline) = split_flag(arg);
        match flag {
            "--summary" => {
                let val = take_flag_value(flag, inline, tail, &mut i)?;
                summary = Some(val.to_owned());
            }
            "--cad" => {
                if inline.is_some() {
                    return Err(CliError::usage("flag '--cad' does not take a value"));
                }
                if saw_no_cad {
                    return Err(CliError::usage("cannot pass both '--cad' and '--no-cad'"));
                }
                saw_cad = true;
                with_cad = true;
            }
            "--no-cad" => {
                if inline.is_some() {
                    return Err(CliError::usage("flag '--no-cad' does not take a value"));
                }
                if saw_cad {
                    return Err(CliError::usage("cannot pass both '--cad' and '--no-cad'"));
                }
                saw_no_cad = true;
                with_cad = false;
            }
            "--sim" => {
                let val = take_flag_value(flag, inline, tail, &mut i)?;
                sim_target = Some(val.to_owned());
            }
            "--force" => {
                if inline.is_some() {
                    return Err(CliError::usage("flag '--force' does not take a value"));
                }
                force = true;
            }
            other if other.starts_with('-') => {
                return Err(CliError::usage(format!(
                    "unknown flag '{other}' for `mmgadget new`"
                )));
            }
            positional => {
                if name.is_some() {
                    return Err(CliError::usage(format!(
                        "unexpected positional argument '{positional}' for `mmgadget new <name>`"
                    )));
                }
                name = Some(positional.to_owned());
            }
        }
        i += 1;
    }

    let name = name.ok_or_else(|| {
        CliError::usage("missing required <name> argument for `mmgadget new <name>`")
    })?;

    Ok(NewOptions {
        name,
        summary,
        with_cad,
        sim_target,
        force,
    })
}

fn parse_verify_args(tail: &[String], globals: &GlobalOpts) -> Result<VerifyOptions, CliError> {
    let mut name: Option<String> = None;
    let mut skip_cad = false;
    let mut skip_sim = false;

    for arg in tail {
        match arg.as_str() {
            "--skip-cad" => skip_cad = true,
            "--skip-sim" => skip_sim = true,
            other if other.starts_with('-') => {
                return Err(CliError::usage(format!(
                    "unknown flag '{other}' for `mmgadget verify`"
                )));
            }
            positional => {
                if name.is_some() {
                    return Err(CliError::usage(format!(
                        "unexpected positional argument '{positional}' for `mmgadget verify <name>`"
                    )));
                }
                name = Some(positional.to_owned());
            }
        }
    }

    let name = name.ok_or_else(|| {
        CliError::usage("missing required <name> argument for `mmgadget verify <name>`")
    })?;

    Ok(VerifyOptions {
        name,
        skip_cad,
        skip_sim,
        mmcad_bin: globals.mmcad_bin.clone(),
        mmsim_bin: globals.mmsim_bin.clone(),
    })
}

fn parse_pack_args(tail: &[String], globals: &GlobalOpts) -> Result<PackOptions, CliError> {
    let mut name: Option<String> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut skip_verify = false;
    let mut skip_cad = false;
    let mut skip_sim = false;

    let mut i = 0usize;
    while i < tail.len() {
        let arg = tail[i].as_str();
        let (flag, inline) = split_flag(arg);
        match flag {
            "--out" | "-o" => {
                let val = take_flag_value(flag, inline, tail, &mut i)?;
                out_dir = Some(PathBuf::from(val));
            }
            "--skip-verify" => {
                if inline.is_some() {
                    return Err(CliError::usage("flag '--skip-verify' does not take a value"));
                }
                skip_verify = true;
            }
            "--skip-cad" => {
                if inline.is_some() {
                    return Err(CliError::usage("flag '--skip-cad' does not take a value"));
                }
                skip_cad = true;
            }
            "--skip-sim" => {
                if inline.is_some() {
                    return Err(CliError::usage("flag '--skip-sim' does not take a value"));
                }
                skip_sim = true;
            }
            other if other.starts_with('-') => {
                return Err(CliError::usage(format!(
                    "unknown flag '{other}' for `mmgadget pack`"
                )));
            }
            positional => {
                if name.is_some() {
                    return Err(CliError::usage(format!(
                        "unexpected positional argument '{positional}' for `mmgadget pack <name>`"
                    )));
                }
                name = Some(positional.to_owned());
            }
        }
        i += 1;
    }

    let name = name.ok_or_else(|| {
        CliError::usage("missing required <name> argument for `mmgadget pack <name>`")
    })?;
    let out_dir = out_dir.ok_or_else(|| {
        CliError::usage("missing required `--out <dir>` flag for `mmgadget pack <name>`")
    })?;

    Ok(PackOptions {
        name,
        out_dir,
        skip_verify,
        skip_cad,
        skip_sim,
        mmcad_bin: globals.mmcad_bin.clone(),
        mmsim_bin: globals.mmsim_bin.clone(),
    })
}

fn split_flag(arg: &str) -> (&str, Option<&str>) {
    if arg.starts_with("--")
        && let Some((k, v)) = arg.split_once('=')
    {
        return (k, Some(v));
    }
    (arg, None)
}

fn take_flag_value<'a>(
    flag: &str,
    inline: Option<&'a str>,
    args: &'a [String],
    idx: &mut usize,
) -> Result<&'a str, CliError> {
    if let Some(v) = inline {
        return Ok(v);
    }
    if *idx + 1 < args.len() {
        *idx += 1;
        Ok(args[*idx].as_str())
    } else {
        Err(CliError::usage(format!(
            "flag '{flag}' requires a value"
        )))
    }
}
