//! Local operator entry point and service identification.

use std::{
    fs::{self, OpenOptions},
    future::Future,
    io::{BufRead, BufReader},
    net::{SocketAddr, TcpStream},
    os::unix::{
        fs::{DirBuilderExt, OpenOptionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use crate::{
    error::{AppError, Result},
    network,
    protocol::Operation,
};

const DATABASE: &str = "aviary.sqlite";
const STARTUP_TIMEOUT: Duration = Duration::from_secs(15);
const SERVICE_CHECK_TIMEOUT: Duration = Duration::from_secs(5);

fn remaining(deadline: Instant) -> Result<Duration> {
    let duration = deadline.saturating_duration_since(Instant::now());
    if duration.is_zero() {
        Err(AppError::Timeout)
    } else {
        Ok(duration)
    }
}

async fn within_deadline<T>(
    deadline: Instant,
    maximum: Duration,
    future: impl Future<Output = T>,
) -> Result<T> {
    tokio::time::timeout(remaining(deadline)?.min(maximum), future)
        .await
        .map_err(|_| AppError::Timeout)
}

#[derive(Debug, serde::Serialize)]
pub struct DefaultPaths {
    pub database: PathBuf,
    pub log: PathBuf,
}

fn resolve_paths(
    data: Option<std::ffi::OsString>,
    state: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
) -> Result<DefaultPaths> {
    fn base(
        value: Option<std::ffi::OsString>,
        home: &Option<std::ffi::OsString>,
        fallback: &str,
        name: &str,
    ) -> Result<PathBuf> {
        let path = match value.filter(|value| !value.is_empty()) {
            Some(value) => PathBuf::from(value),
            None => PathBuf::from(home.as_ref().filter(|value| !value.is_empty()).ok_or_else(
                || AppError::Task(format!("{name} requires an absolute HOME or XDG path")),
            )?)
            .join(fallback),
        };
        if !path.is_absolute() {
            return Err(AppError::Task(format!(
                "{name} must resolve to an absolute path"
            )));
        }
        Ok(path)
    }
    Ok(DefaultPaths {
        database: base(data, &home, ".local/share", "XDG_DATA_HOME")?
            .join("aviary")
            .join(DATABASE),
        log: base(state, &home, ".local/state", "XDG_STATE_HOME")?
            .join("aviary")
            .join("service.log"),
    })
}

pub fn default_paths() -> Result<DefaultPaths> {
    resolve_paths(
        std::env::var_os("XDG_DATA_HOME"),
        std::env::var_os("XDG_STATE_HOME"),
        std::env::var_os("HOME"),
    )
}

fn prepare_paths(paths: DefaultPaths, cwd: &Path) -> Result<DefaultPaths> {
    let data_dir = paths
        .database
        .parent()
        .ok_or_else(|| AppError::Task("database has no parent directory".into()))?;
    let is_data_dir = fs::canonicalize(data_dir)
        .ok()
        .zip(fs::canonicalize(cwd).ok())
        .is_some_and(|(data, current)| data == current);
    if !is_data_dir {
        for name in [
            "aviary.sqlite",
            "aviary.sqlite-wal",
            "aviary.sqlite-shm",
            "aviary.sqlite-journal",
        ] {
            let legacy = cwd.join(name);
            match fs::symlink_metadata(&legacy) {
                Ok(_) => return Err(AppError::Task(format!("Legacy SQLite file {} requires an explicit database path or the offline transition shown by `aviary data-transition`; default startup did not choose a store", legacy.display()))),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {},
                Err(error) => return Err(error.into()),
            }
        }
    }
    for directory in [
        data_dir,
        paths
            .log
            .parent()
            .ok_or_else(|| AppError::Task("log has no parent directory".into()))?,
    ] {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(directory)?;
    }
    Ok(paths)
}

pub fn prepare_default_paths() -> Result<DefaultPaths> {
    prepare_paths(default_paths()?, &std::env::current_dir()?)
}

fn expected_database(path: &Path) -> Result<PathBuf> {
    match fs::canonicalize(path) {
        Ok(path) => Ok(path),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            // A dangling symlink must not be mistaken for a new database.
            match fs::symlink_metadata(path) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    let parent = path
                        .parent()
                        .ok_or_else(|| AppError::Task("database has no parent directory".into()))?;
                    Ok(fs::canonicalize(parent)?.join(
                        path.file_name()
                            .ok_or_else(|| AppError::Task("database has no filename".into()))?,
                    ))
                }
                Err(error) => Err(error.into()),
                Ok(_) => Err(error.into()),
            }
        }
        Err(error) => Err(error.into()),
    }
}

async fn verify_service(address: &str, expected: &Path, deadline: Instant) -> Result<()> {
    let budget = remaining(deadline)?.min(SERVICE_CHECK_TIMEOUT);
    let timeout_ms = budget.as_millis().min(i32::MAX as u128) as i32;
    let info = within_deadline(
        deadline,
        SERVICE_CHECK_TIMEOUT,
        network::call_with_timeout(address, &Operation::ServiceInfo, timeout_ms),
    )
    .await
    .map_err(|error| AppError::Task(format!("Cannot identify service at {address}: {error}")))?
    .map_err(|error| AppError::Task(format!("Cannot identify service at {address}: {error}")))?;
    if info.get("service").and_then(serde_json::Value::as_str) != Some("aviary")
        || info.get("protocol").and_then(serde_json::Value::as_u64) != Some(2)
        || info
            .get("database")
            .and_then(serde_json::Value::as_str)
            .map(Path::new)
            != Some(expected)
    {
        return Err(AppError::Task(format!(
            "Service at {address} is incompatible or uses a different database; expected {}",
            expected.display()
        )));
    }
    Ok(())
}

pub async fn ensure_local(endpoint: &str) -> Result<()> {
    let deadline = Instant::now() + STARTUP_TIMEOUT;
    let address: SocketAddr = endpoint
        .parse()
        .map_err(|error| AppError::Task(format!("invalid default address: {error}")))?;
    if !address.is_ipv4() || !address.ip().is_loopback() || address.port() == 0 {
        return Err(AppError::Task(
            "local startup requires a nonzero IPv4 loopback address".into(),
        ));
    }
    let paths = prepare_default_paths()?;
    let expected = expected_database(&paths.database)?;
    let connect_budget = remaining(deadline)?.min(Duration::from_millis(250));
    if TcpStream::connect_timeout(&address, connect_budget).is_ok() {
        return verify_service(endpoint, &expected, deadline).await;
    }
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(&paths.log)?;
    let mut command = Command::new(std::env::current_exe()?);
    command
        .arg("serve")
        .arg(&paths.database)
        .arg(endpoint)
        .arg("--ready")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(log));
    // SAFETY: setsid is async-signal-safe and the closure performs no
    // allocation or locking between fork and exec. Fail startup if detaching
    // the service from the operator's terminal session fails.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = command.spawn()?;
    let output = child
        .stdout
        .take()
        .ok_or_else(|| AppError::Task("service readiness pipe unavailable".into()))?;
    // Reap a failed child or a service that later exits while this TUI remains
    // open. This detached thread does not keep the process alive on exit.
    std::thread::Builder::new()
        .name("aviary-service-reaper".into())
        .spawn(move || {
            let _ = child.wait();
        })?;
    let (sender, readiness) = tokio::sync::oneshot::channel();
    std::thread::Builder::new()
        .name("aviary-service-ready".into())
        .spawn(move || {
            let mut line = String::new();
            let result = BufReader::new(output).read_line(&mut line).map(|_| line);
            let _ = sender.send(result);
        })?;
    let line = within_deadline(deadline, STARTUP_TIMEOUT, readiness)
        .await
        .map_err(|_| {
            AppError::Task(format!(
                "Local startup timed out; the service may still start. Check {}",
                paths.log.display()
            ))
        })?
        .map_err(|error| AppError::Task(format!("service readiness task failed: {error}")))??;
    if line.trim() != "READY" {
        // Another concurrent launcher may have won the bind. It can serve
        // requests only after opening its database; verify its identity.
        return verify_service(endpoint, &expected, deadline)
            .await
            .map_err(|error| {
                AppError::Task(format!(
                    "Service failed to start or is incompatible: {error}; check {}",
                    paths.log.display()
                ))
            });
    }
    verify_service(endpoint, &expected, deadline).await
}

#[cfg(test)]
mod tests {
    use super::{prepare_paths, resolve_paths, within_deadline};
    use std::time::{Duration, Instant};
    use std::{ffi::OsString, fs, os::unix::fs::PermissionsExt};

    #[tokio::test]
    async fn startup_phases_share_one_deadline() {
        let deadline = Instant::now() + Duration::from_millis(100);
        within_deadline(
            deadline,
            Duration::from_secs(1),
            tokio::time::sleep(Duration::from_millis(30)),
        )
        .await
        .expect("first phase fits");
        let error = within_deadline(
            deadline,
            Duration::from_secs(1),
            tokio::time::sleep(Duration::from_secs(1)),
        )
        .await
        .expect_err("second phase uses the remaining budget");
        assert!(error.to_string().contains("timed out"));
    }

    #[test]
    fn default_paths_are_absolute_and_independent_of_working_directory() -> crate::error::Result<()>
    {
        let base =
            std::env::temp_dir().join(format!("aviary-default-paths-{}", std::process::id()));
        let cwd_a = base.join("a");
        let cwd_b = base.join("b");
        fs::create_dir_all(&cwd_a)?;
        fs::create_dir_all(&cwd_b)?;
        let data = base.join("data");
        let state = base.join("state");
        let make = || {
            resolve_paths(
                Some(data.clone().into_os_string()),
                Some(state.clone().into_os_string()),
                None,
            )
        };
        let first = prepare_paths(make()?, &cwd_a)?;
        let second = prepare_paths(make()?, &cwd_b)?;
        assert_eq!(first.database, second.database);
        assert_eq!(first.log, second.log);
        assert_eq!(first.database, data.join("aviary/aviary.sqlite"));
        assert_eq!(first.log, state.join("aviary/service.log"));
        assert_eq!(
            fs::metadata(data.join("aviary"))?.permissions().mode() & 0o077,
            0
        );
        let fallback = resolve_paths(None, None, Some(OsString::from("/home/example")))?;
        assert_eq!(
            fallback.database.to_string_lossy(),
            "/home/example/.local/share/aviary/aviary.sqlite"
        );
        assert_eq!(
            fallback.log.to_string_lossy(),
            "/home/example/.local/state/aviary/service.log"
        );
        assert!(resolve_paths(
            Some(OsString::from("relative")),
            Some(OsString::from("/state")),
            None
        )
        .is_err());
        assert!(resolve_paths(None, None, None).is_err());
        fs::remove_dir_all(base)?;
        Ok(())
    }

    #[test]
    fn legacy_candidates_block_default_without_modifying_either_store() -> crate::error::Result<()>
    {
        let base = std::env::temp_dir().join(format!("aviary-legacy-guard-{}", std::process::id()));
        let cwd = base.join("old");
        fs::create_dir_all(&cwd)?;
        let make = || {
            resolve_paths(
                Some(base.join("data").into_os_string()),
                Some(base.join("state").into_os_string()),
                None,
            )
        };
        let legacy = cwd.join("aviary.sqlite");
        fs::write(&legacy, b"legacy")?;
        assert!(prepare_paths(make()?, &cwd).is_err());
        assert!(!base.join("data").exists());
        let paths = make()?;
        fs::create_dir_all(
            paths
                .database
                .parent()
                .expect("default database has a parent"),
        )?;
        fs::write(&paths.database, b"new-store")?;
        assert!(prepare_paths(make()?, &cwd).is_err());
        assert_eq!(fs::read(&legacy)?, b"legacy");
        assert_eq!(fs::read(&paths.database)?, b"new-store");
        fs::remove_file(&legacy)?;
        fs::write(cwd.join("aviary.sqlite-wal"), b"wal")?;
        assert!(prepare_paths(make()?, &cwd).is_err());
        fs::remove_file(cwd.join("aviary.sqlite-wal"))?;
        std::os::unix::fs::symlink("missing", &legacy)?;
        assert!(prepare_paths(make()?, &cwd).is_err());
        assert!(fs::symlink_metadata(&legacy)?.file_type().is_symlink());
        fs::remove_file(&legacy)?;
        assert!(prepare_paths(make()?, &cwd).is_ok());
        let data_dir = paths
            .database
            .parent()
            .expect("default database has a parent");
        assert!(prepare_paths(make()?, data_dir).is_ok());
        fs::remove_dir_all(base)?;
        Ok(())
    }
}
