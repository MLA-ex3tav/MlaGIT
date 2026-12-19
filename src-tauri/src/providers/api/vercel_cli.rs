use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use serde::Deserialize;

use crate::domain::error::{AppError, AppResult, ErrorCode};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LocalVercelLink {
    pub project_id: String,
    pub org_id: String,
}

impl LocalVercelLink {
    pub fn read(source_dir: &Path) -> AppResult<Self> {
        let path = source_dir.join(".vercel/project.json");
        let bytes = fs::read(&path).map_err(|err| {
            AppError::new(
                ErrorCode::Config,
                format!(
                    "Vercel: no se pudo leer el vínculo de {}.",
                    source_dir.display()
                ),
            )
            .with_details(err.to_string())
        })?;
        let link: Self = serde_json::from_slice(&bytes).map_err(|err| {
            AppError::new(
                ErrorCode::Config,
                "Vercel: .vercel/project.json no es válido.",
            )
            .with_details(err.to_string())
        })?;
        if !link.project_id.starts_with("prj_")
            || ![&link.project_id, &link.org_id].iter().all(|value| {
                !value.is_empty()
                    && value
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
            })
        {
            return Err(AppError::new(
                ErrorCode::Config,
                "Vercel: el vínculo local tiene identificadores inválidos.",
            ));
        }
        Ok(link)
    }

    pub fn team_id(&self) -> Option<&str> {
        self.org_id
            .starts_with("team_")
            .then_some(self.org_id.as_str())
    }
}

// Set the CLI's token argument inside Node so the credential is not passed on
// the system command line or written to disk. The CLI owns source-file selection.
const CLI_LAUNCHER: &str = r#"
const [cli, ...args] = process.argv.slice(1);
const token = process.env.MLAGIT_VERCEL_TOKEN;
delete process.env.MLAGIT_VERCEL_TOKEN;
process.argv = [process.execPath, cli, ...args, '--token', token];
import(require('node:url').pathToFileURL(cli).href).catch(error => {
  console.error(error.message);
  process.exitCode = 1;
});
"#;

pub(super) async fn deploy(
    source_dir: &Path,
    link: &LocalVercelLink,
    token: &str,
) -> AppResult<reqwest::Url> {
    let cli = find_cli().ok_or_else(|| {
        AppError::new(
            ErrorCode::Config,
            "Vercel: no se encontró Vercel CLI en PATH.",
        )
    })?;
    run_cli(&cli, source_dir, link, token).await
}

fn find_cli() -> Option<PathBuf> {
    let paths = env::var_os("PATH")?;
    env::split_paths(&paths)
        .filter(|dir| dir.is_absolute())
        .find_map(|dir| {
            // npm installs a .cmd shim on Windows and a symlink on Unix.
            #[cfg(windows)]
            let entry = dir.join("node_modules/vercel/dist/vc.js");
            #[cfg(not(windows))]
            let entry = dir.join("vercel").canonicalize().ok()?;
            (entry
                .extension()
                .is_some_and(|ext| matches!(ext.to_str(), Some("js" | "mjs" | "cjs")))
                && entry.is_file())
            .then_some(entry)
        })
}

pub(super) async fn run_cli(
    cli: &Path,
    source_dir: &Path,
    link: &LocalVercelLink,
    token: &str,
) -> AppResult<reqwest::Url> {
    let mut command = tokio::process::Command::new("node");
    command
        .current_dir(source_dir)
        .args(["-e", CLI_LAUNCHER, "--"])
        .arg(cli)
        .args(["deploy", "--prod", "--force", "--yes"])
        .env("MLAGIT_VERCEL_TOKEN", token)
        .env("VERCEL_PROJECT_ID", &link.project_id)
        .env("VERCEL_ORG_ID", &link.org_id)
        .env("NO_COLOR", "1")
        .env_remove("NODE_OPTIONS")
        .stdin(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000); // CREATE_NO_WINDOW

    let output = tokio::time::timeout(Duration::from_secs(1_800), command.output())
        .await
        .map_err(|_| {
            AppError::new(
                ErrorCode::Network,
                "Vercel: se agotó la espera. Revisa el estado en Despliegues.",
            )
        })?
        .map_err(|err| {
            AppError::new(
                ErrorCode::Io,
                "Vercel: no se pudo iniciar la CLI con Node.js.",
            )
            .with_details(err.to_string())
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).replace(token, "[redacted]");
        let reason = stderr
            .lines()
            .rev()
            .find(|line| line.to_lowercase().starts_with("error:") && !line.is_empty());
        let message = match reason {
            Some(reason) => format!("Vercel: {}", reason.trim_start_matches("Error:").trim()),
            None => "Vercel: la CLI no completó el despliegue.".into(),
        };
        return Err(AppError::new(ErrorCode::Config, message).with_details(stderr));
    }

    String::from_utf8_lossy(&output.stdout)
        .lines()
        .rev()
        .filter_map(|line| reqwest::Url::parse(line.trim()).ok())
        .find(|url| {
            url.scheme() == "https"
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none()
        })
        .ok_or_else(|| {
            AppError::new(
                ErrorCode::Config,
                "Vercel: la CLI no devolvió la URL del deployment.",
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cli_reads_the_registered_worktree_and_requests_a_fresh_production_build() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("working copy with spaces");
        fs::create_dir_all(source.join(".vercel")).unwrap();
        fs::write(
            source.join(".vercel/project.json"),
            r#"{"projectId":"prj_current","orgId":"team_current"}"#,
        )
        .unwrap();
        fs::write(source.join("local-only.txt"), "uncommitted source").unwrap();
        let cli = temp.path().join("fixture.cjs");
        fs::write(&cli, r#"
            const assert = require('node:assert/strict');
            assert.equal(require('node:fs').readFileSync('local-only.txt', 'utf8'), 'uncommitted source');
            assert.equal(process.env.VERCEL_PROJECT_ID, 'prj_current');
            assert.equal(process.env.VERCEL_ORG_ID, 'team_current');
            assert.equal(process.env.MLAGIT_VERCEL_TOKEN, undefined);
            assert.deepEqual(process.argv.slice(2), ['deploy', '--prod', '--force', '--yes', '--token', 'fake-token']);
            console.log('https://unique-deployment.vercel.app');
        "#).unwrap();

        let link = LocalVercelLink::read(&source).unwrap();
        let output = run_cli(&cli, &source, &link, "fake-token").await.unwrap();
        assert_eq!(output.host_str(), Some("unique-deployment.vercel.app"));
    }
}
