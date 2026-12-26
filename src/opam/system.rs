//! Detection of the system variables of opam.
//!
//! Reference: <https://github.com/ocaml/opam/blob/2.6.1/src/state/opamSysPoll.ml>

use std::{collections::HashMap, env, fs, process::Command, sync::LazyLock};

use crate::opam::{ast::Value, version::OpamVersion};

pub(super) static ENV: LazyLock<SystemEnv> = LazyLock::new(SystemEnv::new);

pub(super) struct SystemEnv {
    os: String,
    arch: String,
    os_distribution: String,
    os_family: String,
    os_version: String,
}

impl SystemEnv {
    fn new() -> Self {
        let os_distribution = os_distribution();

        SystemEnv {
            os: env::consts::OS.to_string(),
            arch: arch(),
            os_family: os_family(&os_distribution),
            os_distribution,
            os_version: os_version(),
        }
    }

    pub(super) fn opam_env(&self, name: String, version: OpamVersion, post: Option<bool>) -> HashMap<String, Value> {
        let mut ret: HashMap<String, Value> = [
            ("opam-version".to_string(), Value::Str("2.6.1".to_string())),
            ("os".to_string(), Value::Str(self.os.clone())),
            ("arch".to_string(), Value::Str(self.arch.clone())),
            ("os-distribution".to_string(), Value::Str(self.os_distribution.clone())),
            ("os-family".to_string(), Value::Str(self.os_family.clone())),
            ("os-version".to_string(), Value::Str(self.os_version.clone())),
            ("name".to_string(), Value::Str(name)),
            ("version".to_string(), Value::Str(version.0)),
            // TODO: properly support those
            ("build".to_string(), Value::Bool(true)),
            ("with-test".to_string(), Value::Bool(false)),
            ("with-doc".to_string(), Value::Bool(false)),
            ("with-dev-setup".to_string(), Value::Bool(false)),
            ("dev".to_string(), Value::Bool(false)),
        ].into();

        if let Some(post) = post {
            ret.insert("post".to_string(), Value::Bool(post));
        }

        ret
    }
}

fn arch() -> String {
    match env::consts::ARCH {
        "x86" => "x86_32",
        "aarch64" => "arm64",
        "arm" => "arm32",
        "powerpc" => "ppc32",
        "powerpc64" => "ppc64",
        arch => arch,
    }.to_string()
}

fn os_distribution() -> String {
    match env::consts::OS {
        "linux" => os_release_field("ID")
            .or_else(|| command_output("lsb_release", &["-i", "-s"]))
            .unwrap_or("linux".to_string()),
        "macos" if is_installed("brew") => "homebrew".to_string(),
        "macos" if is_installed("port") => "macports".to_string(),
        os => os.to_string(),
    }
}

fn os_family(os_distribution: &str) -> String {
    match env::consts::OS {
        // the first one is the closest relative
        "linux" => os_release_field("ID_LIKE")
            .and_then(|like| like.split_whitespace().next().map(str::to_string))
            .unwrap_or(os_distribution.to_string()),
        "freebsd" | "openbsd" | "netbsd" | "dragonfly" => "bsd".to_string(),
        _ => os_distribution.to_string(),
    }
}

fn os_version() -> String {
    match env::consts::OS {
        "linux" => command_output("lsb_release", &["-s", "-r"])
            .or_else(|| os_release_field("VERSION_ID")),
        "macos" => command_output("sw_vers", &["-productVersion"]),
        _ => command_output("uname", &["-r"]),
    }.unwrap_or_default()
}

fn os_release_field(field: &str) -> Option<String> {
    ["/etc/os-release", "/usr/lib/os-release"]
        .iter()
        .find_map(|path| fs::read_to_string(path).ok())?
        .lines()
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| *key == field)
        .map(|(_, value)| value.trim().trim_matches(['"', '\'']).to_ascii_lowercase())
        .filter(|value| !value.is_empty())
}

fn command_output(command: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(command).args(args).output().ok()?;
    let stdout = String::from_utf8(output.stdout).ok()?.trim().to_ascii_lowercase();

    (output.status.success() && !stdout.is_empty()).then_some(stdout)
}

fn is_installed(command: &str) -> bool {
    env::var_os("PATH")
        .is_some_and(|path| env::split_paths(&path).any(|dir| dir.join(command).is_file()))
}
