use super::{same_name, validate_name, EnvironmentValue, EnvironmentWriteResult};
use crate::CommandError;
use gio::{
    glib::{self, variant::ToVariant, Variant},
    prelude::{CancellableExt, SocketClientExt},
    BusType, Cancellable, DBusCallFlags, DBusConnection, DBusConnectionFlags, SocketClient,
    UnixSocketAddress,
};
use std::{path::PathBuf, time::Duration};

const BUS_TIMEOUT: Duration = Duration::from_secs(5);
const METHOD_TIMEOUT_MS: i32 = 5_000;
const SYSTEMD_BUS: &str = "org.freedesktop.systemd1";
const SYSTEMD_PATH: &str = "/org/freedesktop/systemd1";
const MANAGER_INTERFACE: &str = "org.freedesktop.systemd1.Manager";
const SESSION_UNAVAILABLE: &str = "无法连接 systemd 用户会话";
const READ_FAILED: &str = "无法读取 Linux 用户环境变量";
const WRITE_FAILED: &str = "无法写入 Linux 用户环境变量";
const REMOVE_FAILED: &str = "无法移除 Linux 用户环境变量";
const CHANGED: &str = "用户环境变量已被其他程序修改";
const ROLLBACK_FAILED: &str = "无法回滚 Linux 用户环境变量";

async fn user_manager() -> Result<DBusConnection, CommandError> {
    let cancel = Cancellable::new();
    let pending = {
        let cancel = cancel.clone();
        tokio::task::spawn_blocking(move || connect_to_user_bus(&cancel))
    };
    match tokio::time::timeout(BUS_TIMEOUT, pending).await {
        Ok(Ok(Ok(connection))) => Ok(connection),
        Err(_) => {
            cancel.cancel();
            Err(SESSION_UNAVAILABLE.into())
        }
        _ => Err(SESSION_UNAVAILABLE.into()),
    }
}

fn connect_to_user_bus(cancel: &Cancellable) -> Result<DBusConnection, glib::Error> {
    // 私有连接也适用于用户服务管理器已运行但未启动会话总线的环境。
    if let Some(runtime_dir) = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
    {
        let socket = UnixSocketAddress::new(&runtime_dir.join("systemd/private"));
        if let Ok(stream) = SocketClient::new().connect(&socket, Some(cancel)) {
            if let Ok(connection) = DBusConnection::new_sync(
                &stream,
                None,
                DBusConnectionFlags::AUTHENTICATION_CLIENT,
                None,
                Some(cancel),
            ) {
                return Ok(connection);
            }
        }
    }
    gio::bus_get_sync(BusType::Session, Some(cancel))
}

async fn call(
    manager: &DBusConnection,
    interface: &'static str,
    method: &'static str,
    arguments: Variant,
    failure: &'static str,
) -> Result<Variant, CommandError> {
    let manager = manager.clone();
    tokio::task::spawn_blocking(move || {
        manager
            .call_sync(
                Some(SYSTEMD_BUS),
                SYSTEMD_PATH,
                interface,
                method,
                Some(&arguments),
                None,
                DBusCallFlags::NONE,
                METHOD_TIMEOUT_MS,
                Cancellable::NONE,
            )
            .map_err(|_| failure)
    })
    .await
    .map_err(|_| failure)?
    .map_err(CommandError::from)
}

async fn current_value(
    manager: &DBusConnection,
    name: &str,
) -> Result<Option<String>, CommandError> {
    let reply = call(
        manager,
        "org.freedesktop.DBus.Properties",
        "Get",
        (MANAGER_INTERFACE, "Environment").to_variant(),
        READ_FAILED,
    )
    .await?;
    let values = reply
        .get::<(Variant,)>()
        .and_then(|(values,)| values.get::<Vec<String>>())
        .ok_or(READ_FAILED)?;
    Ok(find_value(values, name))
}

async fn update_value(
    manager: &DBusConnection,
    method: &'static str,
    assignment: &str,
    failure: &'static str,
) -> Result<(), CommandError> {
    call(
        manager,
        MANAGER_INTERFACE,
        method,
        ([assignment].as_slice(),).to_variant(),
        failure,
    )
    .await
    .map(|_| ())
}

fn find_value(values: Vec<String>, name: &str) -> Option<String> {
    values.iter().rev().find_map(|entry| {
        let (variable, value) = entry.split_once('=')?;
        same_name(variable, name).then(|| value.to_owned())
    })
}

pub(crate) async fn read(name: &str) -> Result<Option<EnvironmentValue>, CommandError> {
    validate_name(name)?;
    let manager = user_manager().await?;
    Ok(current_value(&manager, name)
        .await?
        .map(EnvironmentValue::Plain))
}

pub(crate) async fn write(
    name: String,
    secret: &str,
    confirmed_overwrite_name: Option<&str>,
    remember_name: impl FnOnce() -> Result<(), CommandError>,
) -> Result<(EnvironmentWriteResult, bool), CommandError> {
    if secret.contains('\0') {
        return Err("API Key 无法用作环境变量值".into());
    }
    let manager = user_manager().await?;
    let previous = current_value(&manager, &name).await?;
    let mut result = EnvironmentWriteResult {
        name,
        overwrite_required: false,
    };
    if previous.as_deref() == Some(secret) {
        remember_name()?;
        return Ok((result, false));
    }
    if previous.is_some()
        && !confirmed_overwrite_name.is_some_and(|name| same_name(name, &result.name))
    {
        result.overwrite_required = true;
        return Ok((result, false));
    }
    if current_value(&manager, &result.name).await? != previous {
        return Err(CHANGED.into());
    }

    let assignment = format!("{}={secret}", result.name);
    update_value(&manager, "SetEnvironment", &assignment, WRITE_FAILED).await?;
    if let Err(error) = remember_name() {
        if current_value(&manager, &result.name)
            .await
            .map_err(|_| ROLLBACK_FAILED)?
            .as_deref()
            != Some(secret)
        {
            return Err(ROLLBACK_FAILED.into());
        }
        match previous {
            Some(value) => {
                update_value(
                    &manager,
                    "SetEnvironment",
                    &format!("{}={value}", result.name),
                    ROLLBACK_FAILED,
                )
                .await?
            }
            None => {
                update_value(&manager, "UnsetEnvironment", &assignment, ROLLBACK_FAILED).await?
            }
        };
        return Err(error);
    }
    Ok((result, true))
}

pub(crate) async fn remove(name: &str, secret: &str) -> Result<bool, CommandError> {
    validate_name(name)?;
    let manager = user_manager().await?;
    match current_value(&manager, name).await?.as_deref() {
        None => return Ok(false),
        Some(value) if value != secret => return Err(CHANGED.into()),
        Some(_) => {}
    }
    // systemd 对 NAME=VALUE 匹配整条赋值，保留其他程序并发写入的新值。
    update_value(
        &manager,
        "UnsetEnvironment",
        &format!("{name}={secret}"),
        REMOVE_FAILED,
    )
    .await?;
    match current_value(&manager, name).await?.as_deref() {
        Some(value) if value == secret => Err(REMOVE_FAILED.into()),
        Some(_) => Err(CHANGED.into()),
        None => Ok(true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_exact_case_sensitive_name_and_preserves_the_value() {
        let values = vec![
            "example_key=other".to_owned(),
            "EXAMPLE_KEY=test=a b".to_owned(),
        ];
        assert_eq!(
            find_value(values.clone(), "EXAMPLE_KEY").as_deref(),
            Some("test=a b")
        );
        assert_eq!(find_value(values, "EXAMPLE").as_deref(), None);
        assert_eq!(
            validate_name("LD_PRELOAD"),
            Err("环境变量名称为系统保留名称")
        );
    }
}
