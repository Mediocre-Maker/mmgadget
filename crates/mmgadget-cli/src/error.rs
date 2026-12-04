//! Deterministic exit codes and structured CLI error/outcome types.

use crate::json::{JsonObject, JsonValue};

/// Tool identifier emitted in all JSON envelopes.
pub const TOOL_NAME: &str = "mmgadget";
/// CLI package version from Cargo metadata.
pub const TOOL_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Machine-readable schema contract version.
pub const SCHEMA_VERSION: &str = "1.0.0";
/// SPDX license identifier.
pub const LICENSE_ID: &str = "MIT";
/// Upstream repository URL.
pub const REPO_URL: &str = "https://github.com/Mediocre-Maker/mmgadget";

/// Success / all requested gates passed.
pub const EXIT_OK: i32 = 0;
/// Usage/CLI argument error, invalid manifest, unknown gadget, missing tool, or I/O error.
pub const EXIT_ERROR: i32 = 1;
/// Manifest path/integrity failure or CAD/DFM/physics verification gate failure.
pub const EXIT_VERIFY_FAIL: i32 = 2;

/// Structured outcome ready to print to `stdout` / `stderr` and exit.
#[derive(Clone, Debug)]
pub struct CliOutcome {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Typed CLI failure carrying deterministic exit code and machine-readable code.
#[derive(Clone, Debug)]
pub struct CliError {
    pub exit_code: i32,
    pub code: &'static str,
    pub message: String,
    pub details: Option<JsonValue>,
}

impl CliError {
    pub fn usage(message: impl Into<String>) -> Self {
        Self {
            exit_code: EXIT_ERROR,
            code: "usage_error",
            message: message.into(),
            details: None,
        }
    }

    pub fn invalid_gadget_name(message: impl Into<String>) -> Self {
        Self {
            exit_code: EXIT_ERROR,
            code: "invalid_gadget_name",
            message: message.into(),
            details: None,
        }
    }

    pub fn unknown_gadget(name: &str) -> Self {
        Self {
            exit_code: EXIT_ERROR,
            code: "unknown_gadget",
            message: format!("unknown gadget '{name}'"),
            details: Some(JsonObject::new().field("gadget", name).build()),
        }
    }

    pub fn invalid_manifest(message: impl Into<String>) -> Self {
        Self {
            exit_code: EXIT_ERROR,
            code: "invalid_manifest",
            message: message.into(),
            details: None,
        }
    }

    pub fn already_exists(message: impl Into<String>) -> Self {
        Self {
            exit_code: EXIT_ERROR,
            code: "already_exists",
            message: message.into(),
            details: None,
        }
    }

    pub fn missing_tool(tool: &str, message: impl Into<String>) -> Self {
        Self {
            exit_code: EXIT_ERROR,
            code: "missing_tool",
            message: message.into(),
            details: Some(JsonObject::new().field("required_tool", tool).build()),
        }
    }

    pub fn tool_runtime(tool: &str, message: impl Into<String>, details: Option<JsonValue>) -> Self {
        Self {
            exit_code: EXIT_ERROR,
            code: "tool_runtime_error",
            message: format!("{tool}: {}", message.into()),
            details,
        }
    }

    pub fn io(message: impl Into<String>) -> Self {
        Self {
            exit_code: EXIT_ERROR,
            code: "io_error",
            message: message.into(),
            details: None,
        }
    }

    pub fn unsafe_path(message: impl Into<String>) -> Self {
        Self {
            exit_code: EXIT_ERROR,
            code: "unsafe_path",
            message: message.into(),
            details: None,
        }
    }

    pub fn verification_failed(message: impl Into<String>, details: Option<JsonValue>) -> Self {
        Self {
            exit_code: EXIT_VERIFY_FAIL,
            code: "verification_failed",
            message: message.into(),
            details,
        }
    }

    pub fn to_json_value(&self) -> JsonValue {
        let mut obj = JsonObject::new()
            .field("ok", false)
            .field("exit_code", self.exit_code)
            .field("tool", TOOL_NAME)
            .field("version", TOOL_VERSION)
            .field("error_code", self.code)
            .field("error", self.message.as_str());
        if let Some(details) = &self.details {
            obj = obj.field("details", details.clone());
        }
        obj.build()
    }
}
