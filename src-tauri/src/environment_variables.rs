use serde::Serialize;

pub(crate) fn builtin_name(provider_id: &str) -> Option<&'static str> {
    Some(match provider_id {
        "openai" => "OPENAI_API_KEY",
        "claude" | "anthropic" => "ANTHROPIC_API_KEY",
        "gemini" | "aistudio" => "GEMINI_API_KEY",
        "deepseek" => "DEEPSEEK_API_KEY",
        "opencode" => "OPENCODE_API_KEY",
        "qwen" => "DASHSCOPE_API_KEY",
        "kimi" => "MOONSHOT_API_KEY",
        "zhipu" => "ZHIPUAI_API_KEY",
        "mimo" => "MIMO_API_KEY",
        "grok" => "XAI_API_KEY",
        "meta" => "LLAMA_API_KEY",
        "openrouter" => "OPENROUTER_API_KEY",
        "minimax" => "MINIMAX_API_KEY",
        "doubao" => "ARK_API_KEY",
        "hunyuan" => "HUNYUAN_API_KEY",
        "qianfan" => "QIANFAN_API_KEY",
        _ => return None,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EnvironmentWriteResult {
    pub name: String,
    pub overwrite_required: bool,
}

#[cfg(any(windows, target_os = "linux", test))]
pub(crate) enum EnvironmentValue {
    Plain(String),
    #[cfg(any(windows, test))]
    Other,
}

pub(crate) fn scope() -> Option<&'static str> {
    if cfg!(windows) {
        Some("windowsUser")
    } else if cfg!(target_os = "linux") {
        Some("systemdUser")
    } else {
        None
    }
}

#[cfg(any(windows, target_os = "linux"))]
pub(crate) fn same_name(first: &str, second: &str) -> bool {
    if cfg!(windows) {
        first.eq_ignore_ascii_case(second)
    } else {
        first == second
    }
}

pub(crate) fn normalize_name(name: &str) -> Result<Option<String>, &'static str> {
    let name = name.trim();
    if name.is_empty() {
        return Ok(None);
    }
    validate_name(name)?;
    Ok(Some(name.to_owned()))
}

pub(crate) fn validate_name(name: &str) -> Result<(), &'static str> {
    let mut bytes = name.bytes();
    let valid = name.len() <= 128
        && bytes
            .next()
            .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
    if !valid {
        return Err("环境变量名称无效");
    }
    if matches!(
        name.to_ascii_uppercase().as_str(),
        "PATH"
            | "PATHEXT"
            | "COMSPEC"
            | "SYSTEMROOT"
            | "WINDIR"
            | "SYSTEMDRIVE"
            | "TEMP"
            | "TMP"
            | "USERPROFILE"
            | "APPDATA"
            | "LOCALAPPDATA"
            | "PSMODULEPATH"
    ) {
        return Err("环境变量名称为系统保留名称");
    }
    #[cfg(target_os = "linux")]
    if name.starts_with("LD_")
        || name.starts_with("SYSTEMD_")
        || matches!(
            name,
            "BASH_ENV"
                | "ENV"
                | "GCONV_PATH"
                | "GLIBC_TUNABLES"
                | "HOME"
                | "SHELL"
                | "USER"
                | "LOGNAME"
                | "DISPLAY"
                | "WAYLAND_DISPLAY"
                | "DBUS_SESSION_BUS_ADDRESS"
                | "XDG_RUNTIME_DIR"
                | "XDG_CONFIG_HOME"
                | "XDG_CONFIG_DIRS"
                | "XDG_DATA_HOME"
                | "XDG_DATA_DIRS"
                | "SSH_AUTH_SOCK"
        )
    {
        return Err("环境变量名称为系统保留名称");
    }
    Ok(())
}

#[cfg(windows)]
mod windows {
    use super::{same_name, validate_name, EnvironmentValue, EnvironmentWriteResult};
    use crate::CommandError;
    use windows_registry::{Key, Transaction, Type, Value, CURRENT_USER};
    use windows_result::HRESULT;
    use windows_sys::Win32::{
        Foundation::ERROR_FILE_NOT_FOUND,
        UI::WindowsAndMessaging::{
            SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
        },
    };

    fn read_value(key: &Key, name: &str) -> Result<Option<Value>, CommandError> {
        match key.get_value(name) {
            Ok(value)
                if matches!(
                    value.ty(),
                    Type::String | Type::ExpandString | Type::MultiString
                ) && (!value.ends_with(&[0, 0]) || !value.len().is_multiple_of(2)) =>
            {
                Err("无法读取 Windows 用户环境变量".into())
            }
            Ok(value) => Ok(Some(value)),
            Err(error) if error.code() == HRESULT::from_win32(ERROR_FILE_NOT_FOUND) => Ok(None),
            Err(_) => Err("无法读取 Windows 用户环境变量".into()),
        }
    }

    pub(crate) async fn read(name: &str) -> Result<Option<EnvironmentValue>, CommandError> {
        validate_name(name)?;
        let key = match CURRENT_USER.open("Environment") {
            Ok(key) => key,
            Err(error) if error.code() == HRESULT::from_win32(ERROR_FILE_NOT_FOUND) => {
                return Ok(None);
            }
            Err(_) => return Err("无法读取 Windows 用户环境变量".into()),
        };
        read_value(&key, name)?
            .map(|value| {
                if value.ty() == Type::String {
                    String::try_from(value)
                        .map(EnvironmentValue::Plain)
                        .map_err(|_| "无法读取 Windows 用户环境变量".into())
                } else {
                    Ok(EnvironmentValue::Other)
                }
            })
            .transpose()
    }

    pub(crate) async fn remove(name: &str, secret: &str) -> Result<bool, CommandError> {
        validate_name(name)?;
        let transaction = Transaction::new().map_err(|_| "无法移除 Windows 用户环境变量")?;
        let key = match CURRENT_USER
            .options()
            .read()
            .write()
            .transaction(&transaction)
            .open("Environment")
        {
            Ok(key) => key,
            Err(error) if error.code() == HRESULT::from_win32(ERROR_FILE_NOT_FOUND) => {
                return Ok(false)
            }
            Err(_) => return Err("无法移除 Windows 用户环境变量".into()),
        };
        let removed = remove_matching_value(read_value(&key, name)?, secret, || {
            key.remove_value(name)
                .map_err(|_| "无法移除 Windows 用户环境变量".into())
        })?;
        if removed {
            transaction
                .commit()
                .map_err(|_| "无法移除 Windows 用户环境变量")?;
        }
        Ok(removed)
    }

    fn remove_matching_value(
        value: Option<Value>,
        secret: &str,
        remove: impl FnOnce() -> Result<(), CommandError>,
    ) -> Result<bool, CommandError> {
        let Some(value) = value else {
            return Ok(false);
        };
        if value.ty() != Type::String || String::try_from(value).as_deref().ok() != Some(secret) {
            return Err("Windows 用户环境变量已被其他程序修改".into());
        }
        remove()?;
        Ok(true)
    }

    pub(crate) async fn write(
        name: String,
        secret: &str,
        confirmed_overwrite_name: Option<&str>,
        remember_name: impl FnOnce() -> Result<(), CommandError>,
    ) -> Result<(EnvironmentWriteResult, bool), CommandError> {
        if secret.contains('\0') || secret.encode_utf16().count() >= 32_767 {
            return Err("API Key 无法用作环境变量值".into());
        }
        let key = CURRENT_USER
            .options()
            .read()
            .write()
            .create()
            .open("Environment")
            .map_err(|_| "无法打开 Windows 用户环境变量")?;
        let previous = read_value(&key, &name)?;
        let next = Value::from(secret);
        let confirmed =
            confirmed_overwrite_name.is_some_and(|confirmed| same_name(confirmed, &name));
        let outcome = persist_variable(
            previous.as_ref(),
            &next,
            confirmed,
            |expected, value| {
                if read_value(&key, &name)?.as_ref() != expected {
                    return Err("Windows 用户环境变量已被其他程序修改".into());
                }
                match value {
                    Some(value) => key.set_value(&name, value),
                    None => key.remove_value(&name),
                }
                .map_err(|_| "无法写入 Windows 用户环境变量".into())
            },
            remember_name,
        )?;
        Ok((
            EnvironmentWriteResult {
                name,
                overwrite_required: outcome == WriteOutcome::OverwriteRequired,
            },
            outcome == WriteOutcome::Written,
        ))
    }

    #[derive(Debug, PartialEq, Eq)]
    enum WriteOutcome {
        Unchanged,
        OverwriteRequired,
        Written,
    }

    fn persist_variable(
        previous: Option<&Value>,
        next: &Value,
        confirmed: bool,
        store: impl Fn(Option<&Value>, Option<&Value>) -> Result<(), CommandError>,
        remember_name: impl FnOnce() -> Result<(), CommandError>,
    ) -> Result<WriteOutcome, CommandError> {
        if previous == Some(next) {
            remember_name()?;
            return Ok(WriteOutcome::Unchanged);
        }
        if previous.is_some() && !confirmed {
            return Ok(WriteOutcome::OverwriteRequired);
        }
        store(previous, Some(next))?;
        if let Err(error) = remember_name() {
            store(Some(next), previous)
                .map_err(|_| CommandError::from("无法回滚 Windows 用户环境变量"))?;
            return Err(error);
        }
        Ok(WriteOutcome::Written)
    }

    pub(crate) fn notify_change() {
        let environment: Vec<u16> = "Environment\0".encode_utf16().collect();
        // lParam 指向当前调用期间有效的 UTF-16 字符串，Windows 会跨进程传递该消息。
        let delivered = unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                0,
                environment.as_ptr() as isize,
                SMTO_ABORTIFHUNG,
                100,
                std::ptr::null_mut(),
            )
        };
        if delivered == 0 {
            crate::diagnostics::record("WARN", "environment_change_notification_failed", "");
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::cell::RefCell;

        #[test]
        fn validates_custom_variable_names() {
            assert!(validate_name("My_API_2").is_ok());
            for name in ["", "1TOKEN", "WITH SPACE", "KEY=VALUE", "KEY\0", "密钥"] {
                assert_eq!(
                    CommandError::from(validate_name(name).unwrap_err()).code,
                    "ENVIRONMENT_NAME_INVALID"
                );
            }
            assert_eq!(
                CommandError::from(validate_name("Path").unwrap_err()).code,
                "ENVIRONMENT_NAME_RESERVED"
            );
        }

        #[test]
        fn leaves_the_variable_and_metadata_untouched_until_overwrite_is_confirmed() {
            let prior = Value::from("test-prior");
            let next = Value::from("test-next");
            let current = RefCell::new(Some(prior.clone()));
            let store = |expected: Option<&Value>, value: Option<&Value>| {
                assert!(current.borrow().as_ref() == expected);
                current.replace(value.cloned());
                Ok(())
            };
            assert_eq!(
                persist_variable(Some(&prior), &next, false, store, || panic!(
                    "unconfirmed write"
                ))
                .unwrap(),
                WriteOutcome::OverwriteRequired
            );
            assert_eq!(
                persist_variable(Some(&prior), &next, true, store, || Ok(())).unwrap(),
                WriteOutcome::Written
            );
            assert_eq!(
                persist_variable(
                    Some(&next),
                    &next,
                    false,
                    |_, _| panic!("unchanged value written"),
                    || Ok(())
                )
                .unwrap(),
                WriteOutcome::Unchanged
            );
        }

        #[test]
        fn only_removes_a_plain_variable_that_still_contains_the_selected_key() {
            let secret = "test-current-value";
            let mut expanded = Value::from(secret);
            expanded.set_ty(Type::ExpandString);

            for current in [Value::from("test-replacement"), expanded] {
                let error = remove_matching_value(Some(current), secret, || {
                    panic!("removed a different value")
                })
                .unwrap_err();
                assert_eq!(error.code, "ENVIRONMENT_CHANGED");
            }
            assert!(
                !remove_matching_value(None, secret, || panic!("removed a missing value")).unwrap()
            );
            assert!(remove_matching_value(Some(Value::from(secret)), secret, || Ok(())).unwrap());
            let error = remove_matching_value(Some(Value::from(secret)), secret, || {
                Err("无法移除 Windows 用户环境变量".into())
            })
            .unwrap_err();
            assert_eq!(error.code, "ENVIRONMENT_REMOVE_FAILED");
        }

        #[test]
        fn restores_the_exact_previous_registry_value_when_saving_the_name_fails() {
            let mut expanded = Value::from("%TEST_VALUE%");
            expanded.set_ty(windows_registry::Type::ExpandString);
            for previous in [None, Some(expanded)] {
                let current = RefCell::new(previous.clone());
                let result = persist_variable(
                    previous.as_ref(),
                    &Value::from("test-only"),
                    true,
                    |expected, value| {
                        assert!(current.borrow().as_ref() == expected);
                        current.replace(value.cloned());
                        Ok(())
                    },
                    || Err("无法保存本地数据".into()),
                );
                assert_eq!(result.unwrap_err().code, "DATA_SAVE_FAILED");
                assert!(current.into_inner() == previous);
            }
        }

        #[test]
        fn never_remembers_the_name_after_the_registry_rejects_the_write() {
            let error = persist_variable(
                None,
                &Value::from("test-only"),
                false,
                |_, _| Err("无法写入 Windows 用户环境变量".into()),
                || panic!("remembered an unsuccessful write"),
            )
            .unwrap_err();
            assert_eq!(error.code, "ENVIRONMENT_WRITE_FAILED");
        }

        #[test]
        fn reports_a_failed_rollback_when_another_program_changed_the_value() {
            let next = Value::from("test-only");
            let error = persist_variable(
                None,
                &next,
                false,
                |expected, _| {
                    if expected.is_some() {
                        return Err("Windows 用户环境变量已被其他程序修改".into());
                    }
                    Ok(())
                },
                || Err("无法保存本地数据".into()),
            )
            .unwrap_err();
            assert_eq!(error.code, "ENVIRONMENT_ROLLBACK_FAILED");
        }
    }
}

#[cfg(windows)]
pub(crate) use windows::{notify_change, read, remove, write};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub(crate) use linux::{read, remove, write};
