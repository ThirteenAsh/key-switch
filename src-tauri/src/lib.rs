mod diagnostics;
mod environment_variables;
#[cfg(target_os = "linux")]
mod linux_keyring;
mod update_network;

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use environment_variables::EnvironmentWriteResult;
use keyring::Entry;
use serde::{Deserialize, Serialize};
use std::{
    cmp::Ordering,
    fs::{self, OpenOptions},
    io::Write,
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::Manager;
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_updater::UpdaterExt;
use update_network::{NetworkMode, UpdateRequest, DOWNLOAD_TIMEOUT, MANIFEST_TIMEOUT};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    version: String,
    data_directory: String,
    log_directory: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CommandError {
    code: &'static str,
}

impl CommandError {
    fn from_code(code: &'static str) -> Self {
        diagnostics::record("ERROR", "native_command_failed", &format!("code={code}"));
        Self { code }
    }

    fn from_message(message: &str) -> Self {
        let code = command_error_code(message);
        diagnostics::record(
            "ERROR",
            "native_command_failed",
            &format!("code={code} detail={message}"),
        );
        Self { code }
    }
}

impl From<String> for CommandError {
    fn from(message: String) -> Self {
        Self::from_message(&message)
    }
}

impl From<&str> for CommandError {
    fn from(message: &str) -> Self {
        Self::from_message(message)
    }
}

fn command_error_code(message: &str) -> &'static str {
    if message.starts_with("无法解析应用数据目录") {
        "DATA_DIRECTORY_UNAVAILABLE"
    } else if message.starts_with("无法创建日志目录")
        || message.starts_with("无法创建目录")
        || message.starts_with("无法创建应用数据目录")
    {
        "DIRECTORY_CREATE_FAILED"
    } else if message.starts_with("日志写入锁不可用")
        || message.starts_with("无法轮转")
        || message.starts_with("无法打开日志文件")
        || message.starts_with("无法写入日志")
        || message.starts_with("日志格式无效")
    {
        "LOG_UNAVAILABLE"
    } else if message.starts_with("无法打开目录") {
        "DIRECTORY_OPEN_FAILED"
    } else if message.starts_with("无法读取本地数据") {
        "DATA_READ_FAILED"
    } else if message.starts_with("本地数据格式错误") {
        "DATA_INVALID"
    } else if message.starts_with("无法序列化本地数据") || message.starts_with("无法保存本地数据")
    {
        "DATA_SAVE_FAILED"
    } else if message.starts_with("系统密钥库不可用") {
        "KEYRING_UNAVAILABLE"
    } else if message.starts_with("无法读取系统密钥库") {
        "KEYRING_READ_FAILED"
    } else if message.starts_with("无法写入系统密钥库") {
        "KEYRING_WRITE_FAILED"
    } else if message.starts_with("无法从系统密钥库删除") {
        "KEYRING_DELETE_FAILED"
    } else if message.starts_with("无法初始化网络客户端") {
        "NETWORK_CLIENT_FAILED"
    } else if message.starts_with("当前应用版本不符合")
        || message.starts_with("更新版本不符合")
        || message.starts_with("签名更新清单中的版本不符合")
    {
        "VERSION_INVALID"
    } else if message.starts_with("GitHub Releases 响应过大") {
        "UPDATE_RESPONSE_TOO_LARGE"
    } else if message.starts_with("GitHub Releases 数据格式错误") {
        "UPDATE_DATA_INVALID"
    } else if message.starts_with("无法初始化更新检测客户端")
        || message.starts_with("无法连接 GitHub Releases")
        || message.starts_with("GitHub Releases 返回异常状态")
        || message.starts_with("无法读取 GitHub Releases 响应")
    {
        "UPDATE_CHECK_FAILED"
    } else if message.starts_with("更新版本标签无效") {
        "UPDATE_TAG_INVALID"
    } else if message.starts_with("无法生成更新清单地址")
        || message.starts_with("无法配置更新端点")
        || message.starts_with("无法初始化自动更新")
        || message.starts_with("无法读取签名更新清单")
    {
        "UPDATE_MANIFEST_FAILED"
    } else if message.starts_with("更新下载超时") {
        "UPDATE_DOWNLOAD_TIMEOUT"
    } else if message.starts_with("该 Release 没有可安装的更新") {
        "UPDATE_NOT_AVAILABLE"
    } else if message.starts_with("Release 标签与签名更新清单版本不一致") {
        "UPDATE_DATA_INVALID"
    } else if message.starts_with("更新下载或签名验证失败") {
        "UPDATE_DOWNLOAD_FAILED"
    } else if message.starts_with("更新安装失败") {
        "UPDATE_INSTALL_FAILED"
    } else if message.starts_with("无法清空日志") {
        "LOG_CLEAR_FAILED"
    } else if message.starts_with("供应商名称不能为空") {
        "PROVIDER_NAME_REQUIRED"
    } else if message.starts_with("供应商名称已存在") {
        "PROVIDER_NAME_EXISTS"
    } else if message.starts_with("供应商已存在") {
        "PROVIDER_EXISTS"
    } else if message.starts_with("未找到供应商") {
        "PROVIDER_NOT_FOUND"
    } else if message.starts_with("供应商排序数据不完整") {
        "PROVIDER_ORDER_INVALID"
    } else if message.starts_with("供应商检测配置无效") {
        "PROVIDER_VALIDATION_INVALID"
    } else if message.starts_with("供应商图标无效") {
        "PROVIDER_LOGO_INVALID"
    } else if message.starts_with("API Key 不能为空") {
        "API_KEY_REQUIRED"
    } else if message.starts_with("未找到 API Key") {
        "API_KEY_NOT_FOUND"
    } else if message.starts_with("无法写入剪贴板") {
        "CLIPBOARD_WRITE_FAILED"
    } else if message == "当前平台或供应商不支持写入环境变量" {
        "ENVIRONMENT_UNSUPPORTED"
    } else if message == "环境变量名称无效" {
        "ENVIRONMENT_NAME_INVALID"
    } else if message == "环境变量名称为系统保留名称" {
        "ENVIRONMENT_NAME_RESERVED"
    } else if message == "API Key 无法用作环境变量值" {
        "ENVIRONMENT_VALUE_INVALID"
    } else if matches!(
        message,
        "Windows 用户环境变量已被其他程序修改" | "用户环境变量已被其他程序修改"
    ) {
        "ENVIRONMENT_CHANGED"
    } else if matches!(
        message,
        "无法回滚 Windows 用户环境变量" | "无法回滚 Linux 用户环境变量"
    ) {
        "ENVIRONMENT_ROLLBACK_FAILED"
    } else if matches!(
        message,
        "无法读取 Windows 用户环境变量" | "无法读取 Linux 用户环境变量"
    ) {
        "ENVIRONMENT_READ_FAILED"
    } else if matches!(
        message,
        "无法移除 Windows 用户环境变量" | "无法移除 Linux 用户环境变量"
    ) {
        "ENVIRONMENT_REMOVE_FAILED"
    } else if message == "无法连接 systemd 用户会话" {
        "ENVIRONMENT_SESSION_UNAVAILABLE"
    } else if matches!(
        message,
        "无法打开 Windows 用户环境变量"
            | "无法写入 Windows 用户环境变量"
            | "无法写入 Linux 用户环境变量"
    ) {
        "ENVIRONMENT_WRITE_FAILED"
    } else if message.starts_with("无法读取设置文件") {
        "SETTINGS_READ_FAILED"
    } else if message.starts_with("设置文件格式错误")
        || message.starts_with("设置文件版本不受支持")
        || message.starts_with("语言设置无效")
        || message.starts_with("主题设置无效")
    {
        "SETTINGS_INVALID"
    } else if message.starts_with("无法序列化设置文件")
        || message.starts_with("无法保存设置文件")
        || message.starts_with("无法写入设置临时文件")
        || message.starts_with("无法备份设置文件")
        || message.starts_with("无法替换设置文件")
        || message.starts_with("无法恢复设置文件")
    {
        "SETTINGS_SAVE_FAILED"
    } else {
        "UNKNOWN"
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiKeyRecord {
    id: String,
    provider_id: String,
    remark: String,
    secret_id: String,
    status: String,
    #[serde(default)]
    check_error_code: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode")]
enum ValidationConfig {
    #[serde(rename = "none")]
    #[default]
    None,
    #[serde(rename = "openai-compatible")]
    OpenAiCompatible {
        #[serde(rename = "baseUrl")]
        base_url: String,
    },
    #[serde(rename = "bearer")]
    Bearer { endpoint: String },
    #[serde(rename = "api-key-header")]
    ApiKeyHeader {
        endpoint: String,
        #[serde(rename = "headerName")]
        header_name: String,
    },
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProviderRecord {
    id: String,
    name: String,
    abbreviation: String,
    tone: String,
    logo: Option<String>,
    kind: String,
    platform_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    environment_variable_name: Option<String>,
    #[serde(default)]
    validation: ValidationConfig,
    keys: Vec<ApiKeyRecord>,
}

#[derive(Default, Serialize, Deserialize)]
struct AppData {
    providers: Vec<ProviderRecord>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
// 仅保存非敏感应用偏好；API Key 等凭据仍必须保留在系统密钥库中。
struct AppSettings {
    schema_version: u32,
    locale_preference: String,
    theme_preference: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClientLogInput {
    level: String,
    event: String,
    #[serde(default)]
    detail: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            locale_preference: "system".into(),
            theme_preference: "system".into(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ApiKeySummary {
    id: String,
    provider_id: String,
    remark: String,
    masked_value: String,
    status: String,
    check_error_code: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProviderSummary {
    id: String,
    name: String,
    abbreviation: String,
    tone: String,
    logo: Option<String>,
    kind: String,
    platform_url: Option<String>,
    environment_variable_name: Option<String>,
    environment_variable_scope: Option<&'static str>,
    validation: ValidationConfig,
    validation_supported: bool,
    keys: Vec<ApiKeySummary>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateProviderInput {
    id: String,
    name: String,
    abbreviation: String,
    tone: String,
    logo: Option<String>,
    kind: String,
    platform_url: Option<String>,
    environment_variable_name: Option<String>,
    #[serde(default)]
    validation: ValidationConfig,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateProviderInput {
    id: String,
    name: String,
    platform_url: Option<String>,
    environment_variable_name: Option<String>,
    #[serde(default)]
    validation: ValidationConfig,
    logo_update: Option<ProviderLogoUpdate>,
}

#[derive(Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum ProviderLogoUpdate {
    Replace { data_url: String },
    Remove,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateKeyInput {
    provider_id: String,
    remark: String,
    value: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateInfo {
    current_version: String,
    latest_version: String,
    title: String,
    notes: String,
    release_url: String,
    prerelease: bool,
    published_at: Option<String>,
    release_tag: String,
    network_mode: NetworkMode,
    operation_id: String,
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    html_url: String,
    draft: bool,
    prerelease: bool,
    published_at: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum PrereleaseIdentifier {
    Numeric(u64),
    Text(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct SemVersion {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Vec<PrereleaseIdentifier>,
}

impl SemVersion {
    fn parse(value: &str) -> Option<Self> {
        let value = value.trim();
        let value = value.strip_prefix("app-").unwrap_or(value);
        let value = value
            .strip_prefix('v')
            .or_else(|| value.strip_prefix('V'))
            .unwrap_or(value);
        let value = value
            .split_once('+')
            .map(|(version, _)| version)
            .unwrap_or(value);
        let (core, prerelease) = value
            .split_once('-')
            .map(|(core, prerelease)| (core, Some(prerelease)))
            .unwrap_or((value, None));
        let mut numbers = core.split('.');
        let major = numbers.next()?.parse().ok()?;
        let minor = numbers.next()?.parse().ok()?;
        let patch = numbers.next()?.parse().ok()?;
        if numbers.next().is_some() {
            return None;
        }
        let prerelease = prerelease
            .map(|value| {
                value
                    .split('.')
                    .filter(|item| !item.is_empty())
                    .map(|item| {
                        item.parse::<u64>()
                            .map(PrereleaseIdentifier::Numeric)
                            .unwrap_or_else(|_| {
                                PrereleaseIdentifier::Text(item.to_ascii_lowercase())
                            })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(Self {
            major,
            minor,
            patch,
            prerelease,
        })
    }

    fn is_prerelease(&self) -> bool {
        !self.prerelease.is_empty()
    }
}

impl Ord for SemVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        self.major
            .cmp(&other.major)
            .then_with(|| self.minor.cmp(&other.minor))
            .then_with(|| self.patch.cmp(&other.patch))
            .then_with(
                || match (self.prerelease.is_empty(), other.prerelease.is_empty()) {
                    (true, true) => Ordering::Equal,
                    (true, false) => Ordering::Greater,
                    (false, true) => Ordering::Less,
                    (false, false) => {
                        for (left, right) in self.prerelease.iter().zip(&other.prerelease) {
                            let ordering = match (left, right) {
                                (
                                    PrereleaseIdentifier::Numeric(left),
                                    PrereleaseIdentifier::Numeric(right),
                                ) => left.cmp(right),
                                (
                                    PrereleaseIdentifier::Numeric(_),
                                    PrereleaseIdentifier::Text(_),
                                ) => Ordering::Less,
                                (
                                    PrereleaseIdentifier::Text(_),
                                    PrereleaseIdentifier::Numeric(_),
                                ) => Ordering::Greater,
                                (
                                    PrereleaseIdentifier::Text(left),
                                    PrereleaseIdentifier::Text(right),
                                ) => left.cmp(right),
                            };
                            if ordering != Ordering::Equal {
                                return ordering;
                            }
                        }
                        self.prerelease.len().cmp(&other.prerelease.len())
                    }
                },
            )
    }
}

impl PartialOrd for SemVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Deserialize)]
struct UpdateKeyInput {
    id: String,
    remark: String,
    value: String,
}

fn now() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .to_string()
}
const KEYRING_SERVICE: &str = "com.app.key-switch";
const SETTINGS_FILE_NAME: &str = "settings.json";
const SETTINGS_BACKUP_FILE_NAME: &str = "settings.json.bak";
const SETTINGS_TEMP_FILE_NAME: &str = "settings.json.tmp";
const SETTINGS_SCHEMA_VERSION: u32 = 1;
const AUTOMATIC_UPDATES_ENABLED: bool = true;
static SETTINGS_LOCK: Mutex<()> = Mutex::new(());
// 检测会跨网络请求持有数据快照，串行化写操作以免快照覆盖新的供应商元数据。
static DATA_WRITE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn data_file(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| format!("无法解析应用数据目录：{e}"))?
        .join("key-switch-data.json"))
}

fn settings_file(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| format!("无法解析应用数据目录：{e}"))?
        .join(SETTINGS_FILE_NAME))
}

fn settings_backup_file(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(settings_file(app)?
        .parent()
        .ok_or("无法创建应用数据目录")?
        .join(SETTINGS_BACKUP_FILE_NAME))
}

fn valid_locale_preference(value: &str) -> bool {
    matches!(value, "system" | "zh-CN" | "zh-TW" | "en-US" | "ja-JP")
}

fn valid_theme_preference(value: &str) -> bool {
    matches!(value, "system" | "light" | "dark")
}

fn validate_settings(settings: &AppSettings) -> Result<(), String> {
    if settings.schema_version != SETTINGS_SCHEMA_VERSION {
        return Err(format!("设置文件版本不受支持：{}", settings.schema_version));
    }
    if !valid_locale_preference(&settings.locale_preference) {
        return Err("语言设置无效".into());
    }
    if !valid_theme_preference(&settings.theme_preference) {
        return Err("主题设置无效".into());
    }
    Ok(())
}

fn load_settings(app: &tauri::AppHandle) -> Result<AppSettings, String> {
    let file = settings_file(app)?;
    load_settings_from_file(&file)
}

fn load_settings_from_file(file: &PathBuf) -> Result<AppSettings, String> {
    let directory = file.parent().ok_or("无法创建应用数据目录")?;
    let backup = directory.join(SETTINGS_BACKUP_FILE_NAME);

    if !file.exists() && backup.exists() {
        let temporary = file
            .parent()
            .ok_or("无法创建应用数据目录")?
            .join(SETTINGS_TEMP_FILE_NAME);
        if temporary.exists() {
            fs::rename(&temporary, file).map_err(|e| format!("无法恢复设置文件：{e}"))?;
            let _ = fs::remove_file(&backup);
        } else {
            fs::rename(&backup, file).map_err(|e| format!("无法恢复设置文件：{e}"))?;
        }
    }

    let content = fs::read_to_string(file).map_err(|e| format!("无法读取设置文件：{e}"))?;
    let settings: AppSettings =
        serde_json::from_str(&content).map_err(|e| format!("设置文件格式错误：{e}"))?;
    validate_settings(&settings)?;
    Ok(settings)
}

fn save_settings(app: &tauri::AppHandle, settings: &AppSettings) -> Result<(), String> {
    let file = settings_file(app)?;
    save_settings_to_file(&file, settings)
}

fn save_settings_to_file(file: &PathBuf, settings: &AppSettings) -> Result<(), String> {
    validate_settings(settings)?;
    let directory = file.parent().ok_or("无法创建应用数据目录")?;
    fs::create_dir_all(directory).map_err(|e| format!("无法创建应用数据目录：{e}"))?;

    let serialized =
        serde_json::to_string_pretty(settings).map_err(|e| format!("无法序列化设置文件：{e}"))?;
    let temporary = directory.join(SETTINGS_TEMP_FILE_NAME);
    let backup = directory.join(SETTINGS_BACKUP_FILE_NAME);
    let mut output = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&temporary)
        .map_err(|e| format!("无法写入设置临时文件：{e}"))?;
    output
        .write_all(serialized.as_bytes())
        .and_then(|_| output.sync_all())
        .map_err(|e| format!("无法写入设置临时文件：{e}"))?;
    drop(output);

    if backup.exists() {
        fs::remove_file(&backup).map_err(|e| format!("无法备份设置文件：{e}"))?;
    }
    let had_existing_file = file.exists();
    if had_existing_file {
        fs::rename(file, &backup).map_err(|e| format!("无法备份设置文件：{e}"))?;
    }

    if let Err(error) = fs::rename(&temporary, file) {
        if had_existing_file && backup.exists() {
            fs::rename(&backup, file).map_err(|restore_error| {
                format!("无法恢复设置文件：{restore_error}；原始错误：{error}")
            })?;
        }
        let _ = fs::remove_file(&temporary);
        return Err(format!("无法替换设置文件：{error}"));
    }

    if backup.exists() {
        let _ = fs::remove_file(backup);
    }
    Ok(())
}

fn log_directory(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| format!("无法解析应用数据目录：{e}"))?
        .join("logs"))
}

fn append_log(
    app: &tauri::AppHandle,
    level: &str,
    event: &str,
    detail: &str,
) -> Result<(), String> {
    diagnostics::write(&log_directory(app)?, level, event, detail)
}

fn valid_client_log_level(level: &str) -> bool {
    matches!(level, "INFO" | "WARN" | "ERROR")
}

fn valid_client_log_event(event: &str) -> bool {
    !event.is_empty()
        && event.chars().count() <= 80
        && event.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.')
        })
}

fn sanitize_client_log_detail(detail: &str) -> String {
    diagnostics::sanitize(detail)
}

fn open_directory(directory: PathBuf) -> Result<(), String> {
    fs::create_dir_all(&directory).map_err(|e| format!("无法创建目录：{e}"))?;
    #[cfg(target_os = "windows")]
    let mut command = Command::new("explorer");
    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = Command::new("xdg-open");
    command
        .arg(directory)
        .spawn()
        .map_err(|e| format!("无法打开目录：{e}"))?;
    Ok(())
}
fn load_data(app: &tauri::AppHandle) -> Result<AppData, String> {
    let file = data_file(app)?;
    if !file.exists() {
        return Ok(AppData::default());
    }
    serde_json::from_str(&fs::read_to_string(file).map_err(|e| format!("无法读取本地数据：{e}"))?)
        .map_err(|e| format!("本地数据格式错误：{e}"))
}
fn save_data(app: &tauri::AppHandle, data: &AppData) -> Result<(), String> {
    let file = data_file(app)?;
    save_data_to_file(&file, data)
}

fn save_data_to_file(file: &Path, data: &AppData) -> Result<(), String> {
    let directory = file.parent().ok_or("无法创建应用数据目录")?;
    fs::create_dir_all(directory).map_err(|e| format!("无法创建应用数据目录：{e}"))?;
    let serialized =
        serde_json::to_string_pretty(data).map_err(|e| format!("无法序列化本地数据：{e}"))?;
    let mut temporary =
        tempfile::NamedTempFile::new_in(directory).map_err(|e| format!("无法保存本地数据：{e}"))?;
    temporary
        .write_all(serialized.as_bytes())
        .and_then(|_| temporary.as_file().sync_all())
        .map_err(|e| format!("无法保存本地数据：{e}"))?;
    temporary
        .persist(file)
        .map_err(|error| format!("无法保存本地数据：{}", error.error))?;
    Ok(())
}

fn keyring_entry(secret_id: &str) -> Result<Entry, String> {
    Entry::new(KEYRING_SERVICE, secret_id).map_err(|e| format!("系统密钥库不可用：{e}"))
}
fn key_value(key: &ApiKeyRecord) -> Result<String, String> {
    keyring_entry(&key.secret_id)?
        .get_password()
        .map_err(|e| format!("无法读取系统密钥库中的 API Key：{e}"))
}
fn mask(value: &str) -> String {
    let count = value.chars().count();
    if count <= 8 {
        return "••••••••".into();
    }
    format!(
        "{}••••{}",
        value.chars().take(4).collect::<String>(),
        value.chars().skip(count - 4).collect::<String>()
    )
}
fn key_summary(key: &ApiKeyRecord) -> Result<ApiKeySummary, String> {
    Ok(key_summary_with_value(key, &key_value(key)?))
}

fn key_summary_with_value(key: &ApiKeyRecord, value: &str) -> ApiKeySummary {
    ApiKeySummary {
        id: key.id.clone(),
        provider_id: key.provider_id.clone(),
        remark: key.remark.clone(),
        masked_value: mask(value),
        status: key.status.clone(),
        check_error_code: key.check_error_code.clone(),
    }
}
fn provider_environment_variable_name(provider: &ProviderRecord) -> Option<&str> {
    provider.environment_variable_name.as_deref().or_else(|| {
        if provider.kind == "builtin" {
            environment_variables::builtin_name(&provider.id)
        } else {
            None
        }
    })
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProviderEnvironmentStatus {
    has_value: bool,
    matching_key_ids: Vec<String>,
}

#[cfg(any(windows, target_os = "linux", test))]
fn provider_environment_status(
    provider: &ProviderRecord,
    value: Option<environment_variables::EnvironmentValue>,
    read_key: impl Fn(&ApiKeyRecord) -> Result<String, String>,
) -> Result<ProviderEnvironmentStatus, CommandError> {
    use environment_variables::EnvironmentValue;
    let mut status = ProviderEnvironmentStatus::default();
    let Some(value) = value else {
        return Ok(status);
    };
    status.has_value = true;
    match value {
        EnvironmentValue::Plain(value) => {
            for key in &provider.keys {
                if read_key(key)? == value {
                    status.matching_key_ids.push(key.id.clone());
                }
            }
        }
        #[cfg(any(windows, test))]
        EnvironmentValue::Other => {}
    }
    Ok(status)
}

fn summary(provider: &ProviderRecord) -> Result<ProviderSummary, String> {
    let validation_supported = key_validation_spec(provider).is_some();
    let environment_variable_name = provider_environment_variable_name(provider);
    Ok(ProviderSummary {
        id: provider.id.clone(),
        name: provider.name.clone(),
        abbreviation: provider.abbreviation.clone(),
        tone: provider.tone.clone(),
        logo: provider.logo.clone(),
        kind: provider.kind.clone(),
        platform_url: provider.platform_url.clone(),
        environment_variable_name: environment_variable_name.map(str::to_owned),
        environment_variable_scope: environment_variables::scope()
            .filter(|_| provider.kind == "custom" || environment_variable_name.is_some()),
        validation: provider.validation.clone(),
        validation_supported,
        keys: provider
            .keys
            .iter()
            .map(|key| {
                let mut result = key_summary(key)?;
                if !validation_supported {
                    result.status = "unsupported".into();
                    result.check_error_code = None;
                }
                Ok::<ApiKeySummary, String>(result)
            })
            .collect::<Result<Vec<_>, _>>()?,
    })
}

enum KeyValidationSpec {
    Bearer(String),
    ApiKeyHeader { url: String, header_name: String },
    Anthropic,
}

impl KeyValidationSpec {
    fn endpoint(&self) -> &str {
        match self {
            Self::Bearer(url) | Self::ApiKeyHeader { url, .. } => url,
            Self::Anthropic => "https://api.anthropic.com/v1/models?limit=1",
        }
    }
}

fn key_validation_spec(provider: &ProviderRecord) -> Option<KeyValidationSpec> {
    let builtin = match provider.id.as_str() {
        "openai" => Some(KeyValidationSpec::Bearer(
            "https://api.openai.com/v1/models".into(),
        )),
        "claude" | "anthropic" => Some(KeyValidationSpec::Anthropic),
        "gemini" | "aistudio" => Some(KeyValidationSpec::ApiKeyHeader {
            url: "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1".into(),
            header_name: "x-goog-api-key".into(),
        }),
        "deepseek" => Some(KeyValidationSpec::Bearer(
            "https://api.deepseek.com/models".into(),
        )),
        "mimo" => Some(KeyValidationSpec::ApiKeyHeader {
            url: "https://api.xiaomimimo.com/v1/models".into(),
            header_name: "api-key".into(),
        }),
        "qwen" => Some(KeyValidationSpec::Bearer(
            "https://dashscope.aliyuncs.com/api/v1/deployments?page_no=1&page_size=1".into(),
        )),
        "kimi" => Some(KeyValidationSpec::Bearer(
            "https://api.moonshot.cn/v1/models".into(),
        )),
        "grok" => Some(KeyValidationSpec::Bearer(
            "https://api.x.ai/v1/models".into(),
        )),
        "openrouter" => Some(KeyValidationSpec::Bearer(
            "https://openrouter.ai/api/v1/key".into(),
        )),
        "minimax" => Some(KeyValidationSpec::Bearer(
            "https://api.minimaxi.com/v1/models".into(),
        )),
        "doubao" => Some(KeyValidationSpec::Bearer(
            "https://ark.cn-beijing.volces.com/ping".into(),
        )),
        "hunyuan" => Some(KeyValidationSpec::Bearer(
            "https://tokenhub.tencentmaas.com/v1/models".into(),
        )),
        "qianfan" => Some(KeyValidationSpec::Bearer(
            "https://qianfan.baidubce.com/v2/models".into(),
        )),
        "zhipu" => Some(KeyValidationSpec::Bearer(
            "https://open.bigmodel.cn/api/paas/v4/files".into(),
        )),
        _ => None,
    };
    if provider.kind == "builtin" {
        return builtin;
    }

    match &provider.validation {
        ValidationConfig::None => None,
        ValidationConfig::OpenAiCompatible { base_url } => Some(KeyValidationSpec::Bearer(
            format!("{}/models", base_url.trim_end_matches('/')),
        )),
        ValidationConfig::Bearer { endpoint } => Some(KeyValidationSpec::Bearer(endpoint.clone())),
        ValidationConfig::ApiKeyHeader {
            endpoint,
            header_name,
        } => Some(KeyValidationSpec::ApiKeyHeader {
            url: endpoint.clone(),
            header_name: header_name.clone(),
        }),
    }
}

#[derive(Debug, PartialEq)]
struct ValidationOutcome {
    status: &'static str,
    error_code: Option<&'static str>,
}

fn classify_validation_status(status: reqwest::StatusCode) -> ValidationOutcome {
    if status.is_success() {
        ValidationOutcome {
            status: "valid",
            error_code: None,
        }
    } else if status == reqwest::StatusCode::BAD_REQUEST
        || status == reqwest::StatusCode::UNAUTHORIZED
        || status == reqwest::StatusCode::FORBIDDEN
    {
        ValidationOutcome {
            status: "invalid",
            error_code: None,
        }
    } else if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        ValidationOutcome {
            status: "error",
            error_code: Some("rateLimited"),
        }
    } else if status.is_server_error() {
        ValidationOutcome {
            status: "error",
            error_code: Some("serverUnavailable"),
        }
    } else if status.is_redirection() {
        ValidationOutcome {
            status: "error",
            error_code: Some("endpointInvalid"),
        }
    } else {
        ValidationOutcome {
            status: "error",
            error_code: Some("unexpectedStatus"),
        }
    }
}

fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [first, second, ..] = ip.octets();
            ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_broadcast()
                || ip.is_documentation()
                || ip.is_unspecified()
                || ip.is_multicast()
                || first == 0
                || (first == 100 && (64..=127).contains(&second))
                || (first == 198 && (18..=19).contains(&second))
                || first >= 240
        }
        IpAddr::V6(ip) => {
            let segments = ip.segments();
            ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_unique_local()
                || ip.is_unicast_link_local()
                || ip.is_multicast()
                || (segments[0] == 0x2001 && segments[1] == 0x0db8)
                || ip
                    .to_ipv4()
                    .is_some_and(|mapped| is_blocked_ip(IpAddr::V4(mapped)))
        }
    }
}

fn parse_safe_validation_url(value: &str) -> Result<reqwest::Url, String> {
    if value.len() > 2048 {
        return Err("供应商检测配置无效：检测地址过长".into());
    }
    let url = reqwest::Url::parse(value)
        .map_err(|_| "供应商检测配置无效：检测地址格式错误".to_string())?;
    if url.scheme() != "https" {
        return Err("供应商检测配置无效：检测地址必须使用 HTTPS".into());
    }
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("供应商检测配置无效：检测地址不能包含凭据、查询参数或片段".into());
    }
    let host = url
        .host_str()
        .ok_or_else(|| "供应商检测配置无效：检测地址缺少域名".to_string())?;
    let lower_host = host.to_ascii_lowercase();
    if lower_host == "localhost"
        || lower_host.ends_with(".localhost")
        || lower_host.ends_with(".local")
        || lower_host.ends_with(".internal")
        || host.parse::<IpAddr>().is_ok_and(is_blocked_ip)
    {
        return Err("供应商检测配置无效：不允许本地或私有网络地址".into());
    }
    Ok(url)
}

fn valid_header_name(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    !value.is_empty()
        && value.len() <= 64
        && reqwest::header::HeaderName::from_bytes(value.as_bytes()).is_ok()
        && !matches!(
            lower.as_str(),
            "authorization"
                | "cookie"
                | "content-length"
                | "host"
                | "proxy-authorization"
                | "set-cookie"
        )
}

fn normalize_validation_config(
    kind: &str,
    validation: ValidationConfig,
) -> Result<ValidationConfig, String> {
    if kind != "custom" {
        return Ok(ValidationConfig::None);
    }
    match validation {
        ValidationConfig::None => Ok(ValidationConfig::None),
        ValidationConfig::OpenAiCompatible { base_url } => {
            let normalized = base_url.trim().trim_end_matches('/').to_string();
            parse_safe_validation_url(&normalized)?;
            Ok(ValidationConfig::OpenAiCompatible {
                base_url: normalized,
            })
        }
        ValidationConfig::Bearer { endpoint } => {
            let normalized = endpoint.trim().to_string();
            parse_safe_validation_url(&normalized)?;
            Ok(ValidationConfig::Bearer {
                endpoint: normalized,
            })
        }
        ValidationConfig::ApiKeyHeader {
            endpoint,
            header_name,
        } => {
            let normalized_endpoint = endpoint.trim().to_string();
            let normalized_header = header_name.trim().to_string();
            parse_safe_validation_url(&normalized_endpoint)?;
            if !valid_header_name(&normalized_header) {
                return Err("供应商检测配置无效：请求头名称无效或不受允许".into());
            }
            Ok(ValidationConfig::ApiKeyHeader {
                endpoint: normalized_endpoint,
                header_name: normalized_header,
            })
        }
    }
}

struct ResolvedValidationEndpoint {
    host: String,
    addresses: Vec<SocketAddr>,
}

async fn resolve_validation_endpoint(
    spec: &KeyValidationSpec,
) -> Result<ResolvedValidationEndpoint, &'static str> {
    let url = reqwest::Url::parse(spec.endpoint()).map_err(|_| "endpointInvalid")?;
    let host = url.host_str().ok_or("endpointInvalid")?;
    if host.parse::<IpAddr>().is_ok_and(is_blocked_ip) {
        return Err("endpointInvalid");
    }
    let port = url.port_or_known_default().ok_or("endpointInvalid")?;
    let addresses = tokio::net::lookup_host((host, port))
        .await
        .map_err(|_| "network")?;
    let mut safe_addresses = Vec::new();
    for address in addresses {
        if is_blocked_ip(address.ip()) {
            return Err("endpointInvalid");
        }
        safe_addresses.push(address);
    }
    if safe_addresses.is_empty() {
        return Err("network");
    }
    Ok(ResolvedValidationEndpoint {
        host: host.into(),
        addresses: safe_addresses,
    })
}

fn validation_client(resolved: &ResolvedValidationEndpoint) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .connect_timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("Key-Switch/", env!("CARGO_PKG_VERSION")))
        .resolve_to_addrs(&resolved.host, &resolved.addresses)
        .build()
        .map_err(|e| format!("无法初始化网络客户端：{e}"))
}

fn build_validation_request(
    client: &reqwest::Client,
    spec: &KeyValidationSpec,
    value: &str,
) -> Result<reqwest::Request, ()> {
    let request = match spec {
        KeyValidationSpec::Bearer(url) => client.get(url).bearer_auth(value),
        KeyValidationSpec::ApiKeyHeader { url, header_name } => {
            let header =
                reqwest::header::HeaderName::from_bytes(header_name.as_bytes()).map_err(|_| ())?;
            client.get(url).header(header, value)
        }
        KeyValidationSpec::Anthropic => client
            .get("https://api.anthropic.com/v1/models?limit=1")
            .header("x-api-key", value)
            .header("anthropic-version", "2023-06-01"),
    };
    request.build().map_err(|_| ())
}

async fn validate_key(
    client: &reqwest::Client,
    spec: &KeyValidationSpec,
    value: &str,
    provider_id: &str,
    key_id: &str,
) -> ValidationOutcome {
    let started = std::time::Instant::now();
    let request = match build_validation_request(client, spec, value) {
        Ok(request) => request,
        Err(()) => {
            diagnostics::record(
                "WARN",
                "api_key_validation_failed",
                &format!("provider_id={provider_id} key_id={key_id} reason=endpointInvalid"),
            );
            return ValidationOutcome {
                status: "error",
                error_code: Some("endpointInvalid"),
            };
        }
    };
    let (outcome, detail) = match client.execute(request).await {
        Ok(response) => (
            classify_validation_status(response.status()),
            format!("http_status={}", response.status().as_u16()),
        ),
        Err(error) => {
            let code = if error.is_timeout() {
                "timeout"
            } else {
                "network"
            };
            (
                ValidationOutcome {
                    status: "error",
                    error_code: Some(code),
                },
                format!("reason={code} cause={:?}", error.without_url()),
            )
        }
    };
    diagnostics::record(if outcome.status == "error" { "WARN" } else { "INFO" }, "api_key_validation_completed", &format!("provider_id={provider_id} key_id={key_id} status={} error_code={} elapsed_ms={} {detail}", outcome.status, outcome.error_code.unwrap_or("none"), started.elapsed().as_millis()));
    outcome
}

#[cfg(test)]
mod tests {
    use super::{
        apply_provider_update, build_validation_request, classify_validation_status,
        command_error_code, commit_new_key, load_settings_from_file, normalize_validation_config,
        parse_safe_validation_url, provider_environment_status, provider_environment_variable_name,
        sanitize_client_log_detail, save_data_to_file, save_settings_to_file, summary,
        valid_client_log_event, valid_client_log_level, valid_header_name, valid_locale_preference,
        valid_provider_logo, valid_theme_preference, AppData, AppSettings, ClientLogInput,
        KeyValidationSpec, ProviderRecord, SemVersion, ValidationConfig, ValidationOutcome, BASE64,
        SETTINGS_BACKUP_FILE_NAME, SETTINGS_FILE_NAME, SETTINGS_SCHEMA_VERSION,
        SETTINGS_TEMP_FILE_NAME,
    };
    use base64::Engine as _;
    use reqwest::StatusCode;
    use std::{fs, process};

    #[test]
    fn new_key_metadata_failure_rolls_back_the_credential() {
        let deleted = std::cell::Cell::new(false);
        let error = commit_new_key(
            || Err("无法保存本地数据".into()),
            || {
                deleted.set(true);
                true
            },
        )
        .unwrap_err();
        assert_eq!(error.code, "DATA_SAVE_FAILED");
        assert!(deleted.get());
        assert!(commit_new_key(|| Ok(()), || panic!("deleted a saved credential")).is_ok());
    }

    #[test]
    fn classifies_key_validation_responses() {
        assert_eq!(
            classify_validation_status(StatusCode::OK),
            ValidationOutcome {
                status: "valid",
                error_code: None
            }
        );
        assert_eq!(
            classify_validation_status(StatusCode::UNAUTHORIZED),
            ValidationOutcome {
                status: "invalid",
                error_code: None
            }
        );
        assert_eq!(
            classify_validation_status(StatusCode::FORBIDDEN),
            ValidationOutcome {
                status: "invalid",
                error_code: None
            }
        );
        assert_eq!(
            classify_validation_status(StatusCode::TOO_MANY_REQUESTS),
            ValidationOutcome {
                status: "error",
                error_code: Some("rateLimited")
            }
        );
        assert_eq!(
            classify_validation_status(StatusCode::INTERNAL_SERVER_ERROR),
            ValidationOutcome {
                status: "error",
                error_code: Some("serverUnavailable")
            }
        );
    }

    #[test]
    fn keeps_old_provider_data_compatible() {
        let data: AppData = serde_json::from_str(
            r#"{"providers":[{"id":"custom-old","name":"Old","abbreviation":"OL","tone":"gray","logo":null,"kind":"custom","platformUrl":"https://example.com","keys":[{"id":"key-1","providerId":"custom-old","remark":"","secretId":"key-1","status":"untested","lastCheckedAt":null}]}]}"#,
        )
        .unwrap();
        assert_eq!(data.providers[0].validation, ValidationConfig::None);
        assert_eq!(data.providers[0].keys[0].check_error_code, None);
        assert_eq!(provider_environment_variable_name(&data.providers[0]), None);
    }

    #[test]
    fn resolves_builtin_names_by_id_and_loads_saved_custom_names() {
        let mut data: AppData = serde_json::from_value(serde_json::json!({
            "providers": [
                { "id": "claude", "kind": "builtin", "name": "Claude", "abbreviation": "CL", "tone": "orange", "keys": [] },
                { "id": "custom-example", "kind": "custom", "name": "Example", "abbreviation": "EX", "tone": "gray", "keys": [],
                  "environmentVariableName": "EXAMPLE_TOKEN" }
            ]
        })).unwrap();
        let file = tempfile::tempdir().unwrap();
        let path = file.path().join("providers.json");
        save_data_to_file(&path, &data).unwrap();
        data = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(
            provider_environment_variable_name(&data.providers[0]),
            Some("ANTHROPIC_API_KEY")
        );
        assert_eq!(
            provider_environment_variable_name(&data.providers[1]),
            Some("EXAMPLE_TOKEN")
        );
        assert_eq!(
            summary(&data.providers[1])
                .unwrap()
                .environment_variable_scope,
            super::environment_variables::scope()
        );
    }

    #[test]
    fn provider_environment_name_updates_are_optional_validated_and_clearable() {
        let mut provider: ProviderRecord = serde_json::from_value(serde_json::json!({
            "id": "openai", "kind": "builtin", "name": "OpenAI", "abbreviation": "OP", "tone": "blue", "keys": []
        })).unwrap();
        let mut update = serde_json::json!({ "id": "openai", "name": "OpenAI", "environmentVariableName": "  MY_OPENAI_KEY  " });
        apply_provider_update(
            &mut provider,
            serde_json::from_value(update.clone()).unwrap(),
        )
        .unwrap();
        assert_eq!(
            provider_environment_variable_name(&provider),
            Some("MY_OPENAI_KEY")
        );

        update["environmentVariableName"] = serde_json::Value::Null;
        apply_provider_update(
            &mut provider,
            serde_json::from_value(update.clone()).unwrap(),
        )
        .unwrap();
        assert_eq!(
            provider_environment_variable_name(&provider),
            Some("MY_OPENAI_KEY")
        );

        update["environmentVariableName"] = serde_json::json!("Path");
        let error = apply_provider_update(
            &mut provider,
            serde_json::from_value(update.clone()).unwrap(),
        )
        .unwrap_err();
        assert_eq!(command_error_code(&error), "ENVIRONMENT_NAME_RESERVED");
        assert_eq!(
            provider_environment_variable_name(&provider),
            Some("MY_OPENAI_KEY")
        );

        update["environmentVariableName"] = serde_json::json!("");
        apply_provider_update(&mut provider, serde_json::from_value(update).unwrap()).unwrap();
        assert_eq!(
            provider_environment_variable_name(&provider),
            Some("OPENAI_API_KEY")
        );
    }

    #[test]
    fn identifies_environment_keys_by_complete_value_for_the_selected_provider() {
        let provider: ProviderRecord = serde_json::from_value(serde_json::json!({
            "id": "custom-example", "kind": "custom", "name": "Example", "abbreviation": "EX", "tone": "gray",
            "environmentVariableName": "EXAMPLE_TOKEN",
            "keys": [
                { "id": "first", "providerId": "custom-example", "secretId": "first", "remark": "", "status": "untested" },
                { "id": "second", "providerId": "custom-example", "secretId": "second", "remark": "", "status": "untested" }
            ]
        })).unwrap();
        use super::environment_variables::EnvironmentValue;
        let status = provider_environment_status(
            &provider,
            Some(EnvironmentValue::Plain("sample-second-0123".to_owned())),
            |key| Ok(format!("sample-{}-0123", key.secret_id)),
        )
        .unwrap();
        assert!(status.has_value);
        assert_eq!(status.matching_key_ids, ["second"]);

        let status = provider_environment_status(&provider, None, |_| {
            panic!("read a credential when the environment variable does not exist")
        })
        .unwrap();
        assert!(!status.has_value);
        assert!(status.matching_key_ids.is_empty());

        let status = provider_environment_status(&provider, Some(EnvironmentValue::Other), |_| {
            panic!("read a credential for a non-string registry value")
        })
        .unwrap();
        assert!(status.has_value);
        assert!(status.matching_key_ids.is_empty());

        assert_eq!(
            command_error_code("无法读取 Windows 用户环境变量"),
            "ENVIRONMENT_READ_FAILED"
        );
        assert_eq!(
            command_error_code("无法连接 systemd 用户会话"),
            "ENVIRONMENT_SESSION_UNAVAILABLE"
        );
        assert_eq!(
            command_error_code("无法读取 Linux 用户环境变量"),
            "ENVIRONMENT_READ_FAILED"
        );
        assert_eq!(
            command_error_code("无法写入 Linux 用户环境变量"),
            "ENVIRONMENT_WRITE_FAILED"
        );
        assert_eq!(
            command_error_code("无法移除 Linux 用户环境变量"),
            "ENVIRONMENT_REMOVE_FAILED"
        );
        assert_eq!(
            command_error_code("无法回滚 Linux 用户环境变量"),
            "ENVIRONMENT_ROLLBACK_FAILED"
        );
    }

    #[test]
    fn updates_custom_provider_logo_without_resetting_key_checks() {
        const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/eZYAAAAASUVORK5CYII=";
        let mut provider: ProviderRecord = serde_json::from_value(serde_json::json!({
            "id": "custom-example",
            "name": "Example",
            "abbreviation": "EX",
            "tone": "gray",
            "kind": "custom",
            "logo": "previous-logo",
            "validation": { "mode": "bearer", "endpoint": "https://example.com/check" },
            "keys": [{
                "id": "key-1",
                "providerId": "custom-example",
                "remark": "",
                "secretId": "key-1",
                "status": "valid",
            }],
        }))
        .unwrap();
        let base_input = serde_json::json!({
            "id": provider.id,
            "name": provider.name,
            "validation": provider.validation,
        });

        let unchanged = serde_json::from_value(base_input.clone()).unwrap();
        apply_provider_update(&mut provider, unchanged).unwrap();
        assert_eq!(provider.logo.as_deref(), Some("previous-logo"));

        let mut edited = base_input.clone();
        edited["logoUpdate"] = serde_json::json!({ "action": "replace", "dataUrl": PNG });
        let replacement = serde_json::from_value(edited.clone()).unwrap();
        apply_provider_update(&mut provider, replacement).unwrap();
        assert_eq!(provider.logo.as_deref(), Some(PNG));
        assert_eq!(provider.keys[0].status, "valid");
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("metadata.json");
        let mut data = AppData {
            providers: vec![provider.clone()],
        };
        save_data_to_file(&file, &data).unwrap();
        let reloaded: AppData = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(reloaded.providers[0].logo.as_deref(), Some(PNG));

        edited["logoUpdate"]["dataUrl"] = serde_json::json!("data:image/png;base64,AAAA");
        let invalid = serde_json::from_value(edited).unwrap();
        let error = apply_provider_update(&mut provider, invalid).unwrap_err();
        assert_eq!(command_error_code(&error), "PROVIDER_LOGO_INVALID");
        assert_eq!(provider.logo.as_deref(), Some(PNG));

        let mut removed = base_input;
        removed["logoUpdate"] = serde_json::json!({ "action": "remove" });
        let removal = serde_json::from_value(removed.clone()).unwrap();
        apply_provider_update(&mut provider, removal).unwrap();
        assert!(provider.logo.is_none());
        assert_eq!(provider.keys[0].status, "valid");
        data.providers[0] = provider.clone();
        save_data_to_file(&file, &data).unwrap();
        let reloaded: AppData = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert!(reloaded.providers[0].logo.is_none());

        provider.kind = "builtin".into();
        provider.logo = Some("builtin-logo".into());
        let removal = serde_json::from_value(removed).unwrap();
        apply_provider_update(&mut provider, removal).unwrap();
        assert_eq!(provider.logo.as_deref(), Some("builtin-logo"));
    }

    #[test]
    fn validates_provider_logo_format_and_size() {
        assert!(valid_provider_logo("data:image/jpeg;base64,/9j/"));
        assert!(valid_provider_logo(
            "data:image/webp;base64,UklGRgAAAABXRUJQ"
        ));
        assert!(!valid_provider_logo("data:image/png;base64,/9j/"));
        assert!(!valid_provider_logo(
            "data:image/svg+xml;base64,iVBORw0KGgo="
        ));
        assert!(!valid_provider_logo("https://example.com/logo.png"));
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.resize(2 * 1024 * 1024, 0);
        assert!(valid_provider_logo(&format!(
            "data:image/png;base64,{}",
            BASE64.encode(&png)
        )));
        png.push(0);
        assert!(!valid_provider_logo(&format!(
            "data:image/png;base64,{}",
            BASE64.encode(&png)
        )));
    }

    #[test]
    fn validates_custom_provider_check_configuration() {
        assert!(parse_safe_validation_url("https://api.example.com/v1/models").is_ok());
        for unsafe_url in [
            "http://api.example.com/v1/models",
            "https://localhost/v1/models",
            "https://127.0.0.1/v1/models",
            "https://10.0.0.1/v1/models",
            "https://user:pass@example.com/v1/models",
            "https://api.example.com/v1/models?key=value",
        ] {
            assert!(
                parse_safe_validation_url(unsafe_url).is_err(),
                "{unsafe_url}"
            );
        }
        assert!(valid_header_name("x-api-key"));
        assert!(!valid_header_name("Authorization"));
        assert!(!valid_header_name("bad header"));

        assert_eq!(
            normalize_validation_config(
                "custom",
                ValidationConfig::OpenAiCompatible {
                    base_url: " https://api.example.com/v1/ ".into(),
                },
            )
            .unwrap(),
            ValidationConfig::OpenAiCompatible {
                base_url: "https://api.example.com/v1".into(),
            }
        );
    }

    #[test]
    fn builds_supported_key_authentication_requests() {
        let client = reqwest::Client::new();
        let bearer = build_validation_request(
            &client,
            &KeyValidationSpec::Bearer("https://api.example.com/v1/models".into()),
            "test-key",
        )
        .unwrap();
        assert_eq!(bearer.headers()["authorization"], "Bearer test-key");

        let header = build_validation_request(
            &client,
            &KeyValidationSpec::ApiKeyHeader {
                url: "https://api.example.com/v1/models".into(),
                header_name: "x-api-key".into(),
            },
            "test-key",
        )
        .unwrap();
        assert_eq!(header.headers()["x-api-key"], "test-key");
    }

    #[test]
    fn compares_release_versions_using_semver_precedence() {
        let alpha = SemVersion::parse("v0.0.2-alpha").unwrap();
        let next_alpha = SemVersion::parse("app-v0.0.3-alpha.1").unwrap();
        let stable = SemVersion::parse("0.0.3").unwrap();
        assert!(next_alpha > alpha);
        assert!(stable > next_alpha);
        assert!(SemVersion::parse("invalid").is_none());
    }

    #[test]
    fn maps_internal_errors_to_stable_command_codes() {
        assert_eq!(
            command_error_code("更新下载超时，请检查网络后重试"),
            "UPDATE_DOWNLOAD_TIMEOUT"
        );
        assert_eq!(
            command_error_code("供应商名称已存在"),
            "PROVIDER_NAME_EXISTS"
        );
        assert_eq!(
            command_error_code("无法保存设置文件：disk full"),
            "SETTINGS_SAVE_FAILED"
        );
        assert_eq!(command_error_code("主题设置无效"), "SETTINGS_INVALID");
        assert_eq!(
            command_error_code("供应商检测配置无效：检测地址必须使用 HTTPS"),
            "PROVIDER_VALIDATION_INVALID"
        );
        assert_eq!(command_error_code("unexpected"), "UNKNOWN");
    }

    #[test]
    fn validates_supported_locale_preferences() {
        for locale in ["system", "zh-CN", "zh-TW", "en-US", "ja-JP"] {
            assert!(valid_locale_preference(locale));
        }
        assert!(!valid_locale_preference("fr-FR"));
    }

    #[test]
    fn fills_missing_settings_fields_with_schema_defaults() {
        let settings: AppSettings =
            serde_json::from_str(r#"{"localePreference":"en-US"}"#).unwrap();
        assert_eq!(settings.schema_version, SETTINGS_SCHEMA_VERSION);
        assert_eq!(settings.locale_preference, "en-US");
        assert_eq!(settings.theme_preference, "system");
    }

    #[test]
    fn validates_supported_theme_preferences() {
        for theme in ["system", "light", "dark"] {
            assert!(valid_theme_preference(theme));
        }
        assert!(!valid_theme_preference("sepia"));
    }

    #[test]
    fn validates_and_sanitizes_client_log_entries() {
        for level in ["INFO", "WARN", "ERROR"] {
            assert!(valid_client_log_level(level));
        }
        assert!(!valid_client_log_level("DEBUG"));
        assert!(valid_client_log_event("vue_error"));
        assert!(valid_client_log_event("tauri.command.failed"));
        assert!(!valid_client_log_event("vue error"));
        assert!(!valid_client_log_event(""));
        assert_eq!(
            sanitize_client_log_detail("first\nsecond\rthird"),
            "firstsecondthird"
        );
        let entry: ClientLogInput =
            serde_json::from_str(r#"{"level":"INFO","event":"frontend_started"}"#).unwrap();
        assert_eq!(entry.detail, None);
    }

    #[test]
    fn persists_settings_and_recovers_an_interrupted_replacement() {
        let directory = std::env::temp_dir().join(format!(
            "key-switch-settings-test-{}-{}",
            process::id(),
            super::now()
        ));
        fs::create_dir_all(&directory).unwrap();
        let file = directory.join(SETTINGS_FILE_NAME);
        let initial = AppSettings {
            schema_version: SETTINGS_SCHEMA_VERSION,
            locale_preference: "en-US".into(),
            theme_preference: "light".into(),
        };
        save_settings_to_file(&file, &initial).unwrap();
        let loaded_initial = load_settings_from_file(&file).unwrap();
        assert_eq!(loaded_initial.locale_preference, "en-US");
        assert_eq!(loaded_initial.theme_preference, "light");

        let replacement = AppSettings {
            schema_version: SETTINGS_SCHEMA_VERSION,
            locale_preference: "ja-JP".into(),
            theme_preference: "dark".into(),
        };
        fs::write(
            directory.join(SETTINGS_TEMP_FILE_NAME),
            serde_json::to_string_pretty(&replacement).unwrap(),
        )
        .unwrap();
        fs::rename(&file, directory.join(SETTINGS_BACKUP_FILE_NAME)).unwrap();
        let loaded_replacement = load_settings_from_file(&file).unwrap();
        assert_eq!(loaded_replacement.locale_preference, "ja-JP");
        assert_eq!(loaded_replacement.theme_preference, "dark");

        fs::remove_dir_all(directory).unwrap();
    }
}

#[tauri::command]
fn load_app_settings(
    app: tauri::AppHandle,
    legacy_locale_preference: Option<String>,
) -> Result<AppSettings, CommandError> {
    let _guard = SETTINGS_LOCK
        .lock()
        .map_err(|_| CommandError::from("无法读取设置文件：设置锁不可用"))?;
    let file = settings_file(&app)?;
    let backup = settings_backup_file(&app)?;

    let settings = if file.exists() || backup.exists() {
        load_settings(&app)?
    } else {
        let mut settings = AppSettings::default();
        if let Some(preference) = legacy_locale_preference {
            if valid_locale_preference(&preference) {
                settings.locale_preference = preference;
            }
        }
        save_settings(&app, &settings)?;
        let _ = append_log(&app, "INFO", "settings_initialized", "success");
        settings
    };

    Ok(settings)
}

#[tauri::command]
fn save_app_settings(
    app: tauri::AppHandle,
    settings: AppSettings,
) -> Result<AppSettings, CommandError> {
    let _guard = SETTINGS_LOCK
        .lock()
        .map_err(|_| CommandError::from("无法写入设置临时文件：设置锁不可用"))?;
    save_settings(&app, &settings)?;
    let _ = append_log(&app, "INFO", "settings_saved", "success");
    Ok(settings)
}

#[tauri::command]
fn get_app_info(app: tauri::AppHandle) -> Result<AppInfo, CommandError> {
    let log_directory = log_directory(&app)?;
    Ok(AppInfo {
        version: app.package_info().version.to_string(),
        data_directory: app
            .path()
            .app_data_dir()
            .map_err(|e| format!("无法解析应用数据目录：{e}"))?
            .display()
            .to_string(),
        log_directory: log_directory.display().to_string(),
    })
}

#[tauri::command]
async fn check_for_updates(
    app: tauri::AppHandle,
    network_mode: Option<NetworkMode>,
    operation_id: Option<String>,
) -> Result<Option<UpdateInfo>, CommandError> {
    let request = UpdateRequest::new(network_mode, operation_id, "check");
    const RELEASES_API: &str =
        "https://api.github.com/repos/ThirteenAsh/key-switch/releases?per_page=20";
    const RELEASE_URL_PREFIX: &str = "https://github.com/ThirteenAsh/key-switch/releases/";
    const MAX_RESPONSE_SIZE: usize = 512 * 1024;

    let current_version_text = app.package_info().version.to_string();
    let current_version =
        SemVersion::parse(&current_version_text).ok_or("当前应用版本不符合 SemVer 规范")?;
    let endpoint =
        reqwest::Url::parse(RELEASES_API).map_err(|e| format!("无法生成更新清单地址：{e}"))?;
    request.log(
        "INFO",
        "check",
        "request",
        &format!(
            "proxy_source={} host=api.github.com current_version={current_version_text}",
            request.proxy_source(&endpoint)
        ),
    );
    let client = request
        .configure(reqwest::Client::builder())
        .timeout(Duration::from_secs(12))
        .user_agent(concat!(
            "Key-Switch-Update-Check/",
            env!("CARGO_PKG_VERSION")
        ))
        .build()
        .map_err(|e| format!("无法初始化更新检测客户端：{e}"))?;
    let response = client
        .get(RELEASES_API)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .map_err(|e| request.network_error("check", &endpoint, "UPDATE_CHECK_FAILED", &e))?;
    request.log(
        "INFO",
        "check",
        "response",
        &format!("status={}", response.status().as_u16()),
    );
    if !response.status().is_success() {
        return Err(request.error(
            "check",
            response.url(),
            "UPDATE_CHECK_FAILED",
            true,
            &format!("status={}", response.status().as_u16()),
        ));
    }
    if response.content_length().unwrap_or(0) > MAX_RESPONSE_SIZE as u64 {
        return Err("GitHub Releases 响应过大".into());
    }
    let mut response = response;
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| request.network_error("check", &endpoint, "UPDATE_CHECK_FAILED", &e))?
    {
        if body.len() + chunk.len() > MAX_RESPONSE_SIZE {
            return Err(request.error(
                "check",
                &endpoint,
                "UPDATE_RESPONSE_TOO_LARGE",
                false,
                "reason=response_size_limit",
            ));
        }
        body.extend_from_slice(&chunk);
    }
    let releases: Vec<GithubRelease> =
        serde_json::from_slice(&body).map_err(|e| format!("GitHub Releases 数据格式错误：{e}"))?;

    let candidate = releases
        .into_iter()
        .filter(|release| !release.draft && release.html_url.starts_with(RELEASE_URL_PREFIX))
        .filter_map(|release| {
            SemVersion::parse(&release.tag_name).map(|version| (release, version))
        })
        .filter(|(release, version)| {
            version > &current_version && (current_version.is_prerelease() || !release.prerelease)
        })
        .max_by(|(_, left), (_, right)| left.cmp(right));

    let Some((release, _)) = candidate else {
        request.log("INFO", "check", "completed", "available=false");
        return Ok(None);
    };
    let notes = release
        .body
        .unwrap_or_default()
        .chars()
        .take(4000)
        .collect();
    let update = UpdateInfo {
        current_version: current_version_text,
        latest_version: release
            .tag_name
            .trim_start_matches("app-")
            .trim_start_matches('v')
            .into(),
        title: release.name.unwrap_or_else(|| release.tag_name.clone()),
        notes,
        release_url: release.html_url,
        prerelease: release.prerelease,
        published_at: release.published_at,
        release_tag: release.tag_name,
        network_mode: request.mode,
        operation_id: request.id.clone(),
    };
    request.log(
        "INFO",
        "check",
        "completed",
        &format!("available=true target_version={}", update.latest_version),
    );
    Ok(Some(update))
}

#[tauri::command]
async fn install_update(
    app: tauri::AppHandle,
    release_tag: String,
    network_mode: Option<NetworkMode>,
    operation_id: Option<String>,
) -> Result<(), CommandError> {
    let request = UpdateRequest::new(network_mode, operation_id, "manifest");
    let tag_is_safe = release_tag.len() <= 64
        && release_tag
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '.' | '-'))
        && (release_tag.starts_with('v') || release_tag.starts_with("app-v"));
    if !tag_is_safe {
        return Err("更新版本标签无效".into());
    }
    let expected_version = SemVersion::parse(&release_tag).ok_or("更新版本不符合 SemVer 规范")?;
    let endpoint = reqwest::Url::parse(&format!(
        "https://github.com/ThirteenAsh/key-switch/releases/download/{release_tag}/latest.json"
    ))
    .map_err(|e| format!("无法生成更新清单地址：{e}"))?;
    request.log(
        "INFO",
        "manifest",
        "request",
        &format!(
            "tag={release_tag} proxy_source={} host=github.com",
            request.proxy_source(&endpoint)
        ),
    );
    let mode = request.mode;
    let updater = app
        .updater_builder()
        .endpoints(vec![endpoint.clone()])
        .map_err(|e| format!("无法配置更新端点：{e}"))?
        .configure_client(move |builder| {
            let builder = builder
                .connect_timeout(Duration::from_secs(5))
                .timeout(DOWNLOAD_TIMEOUT)
                .redirect(reqwest::redirect::Policy::limited(5));
            if mode == NetworkMode::Direct {
                builder.no_proxy()
            } else {
                builder
            }
        })
        .build()
        .map_err(|e| format!("无法初始化自动更新：{e}"))?;
    let update = tokio::time::timeout(MANIFEST_TIMEOUT, updater.check())
        .await
        .map_err(|_| {
            request.error(
                "manifest",
                &endpoint,
                "UPDATE_DOWNLOAD_TIMEOUT",
                true,
                "reason=timeout timeout_seconds=15",
            )
        })?
        .map_err(|e| request.updater_error("manifest", &endpoint, "UPDATE_MANIFEST_FAILED", &e))?
        .ok_or("该 Release 没有可安装的更新")?;
    let manifest_version =
        SemVersion::parse(&update.version).ok_or("签名更新清单中的版本不符合 SemVer 规范")?;
    if manifest_version != expected_version {
        return Err("Release 标签与签名更新清单版本不一致".into());
    }
    let download_url = &update.download_url;
    if download_url.scheme() != "https"
        || !matches!(
            download_url.host_str(),
            Some(
                "github.com"
                    | "api.github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
            )
        )
    {
        return Err(request.error(
            "manifest",
            &endpoint,
            "UPDATE_DATA_INVALID",
            false,
            "reason=untrusted_download_host",
        ));
    }
    request.log(
        "INFO",
        "manifest",
        "completed",
        &format!("target_version={}", update.version),
    );
    request.log(
        "INFO",
        "download",
        "started",
        &format!(
            "host={} proxy_source={} signature_check=pending",
            download_url.host_str().unwrap_or("unknown"),
            request.proxy_source(download_url)
        ),
    );
    const MAX_DOWNLOAD_SIZE: u64 = 256 * 1024 * 1024;
    let limit_reached = tokio::sync::Notify::new();
    let mut downloaded = 0u64;
    let mut logged = 0u64;
    let download = update.download(
        |chunk, total| {
            downloaded += chunk as u64;
            if downloaded > MAX_DOWNLOAD_SIZE || total.is_some_and(|size| size > MAX_DOWNLOAD_SIZE)
            {
                limit_reached.notify_one();
            }
            if downloaded - logged >= 2 * 1024 * 1024 {
                logged = downloaded;
                request.log(
                    "INFO",
                    "download",
                    "progress",
                    &format!("bytes={downloaded} total={}", total.unwrap_or(0)),
                );
            }
        },
        || {},
    );
    let update_bytes = tokio::time::timeout(DOWNLOAD_TIMEOUT, async {
        tokio::select! {
            biased;
            _ = limit_reached.notified() => Err(request.error("download", download_url, "UPDATE_RESPONSE_TOO_LARGE", false, "reason=download_size_limit")),
            result = download => result.map_err(|e| request.updater_error("download", download_url, "UPDATE_DOWNLOAD_FAILED", &e)),
        }
    }).await.map_err(|_| request.error("download", download_url, "UPDATE_DOWNLOAD_TIMEOUT", true, "reason=timeout timeout_seconds=300"))??;
    if update_bytes.len() as u64 > MAX_DOWNLOAD_SIZE {
        return Err(request.error(
            "download",
            download_url,
            "UPDATE_RESPONSE_TOO_LARGE",
            false,
            "reason=download_size_limit",
        ));
    }
    request.log(
        "INFO",
        "download",
        "completed",
        &format!("bytes={} signature_check=passed", update_bytes.len()),
    );
    update
        .install(update_bytes)
        .map_err(|e| request.updater_error("install", download_url, "UPDATE_INSTALL_FAILED", &e))?;
    request.log("INFO", "install", "completed", "restart=pending");
    app.restart();
}
#[tauri::command]
fn open_data_directory(app: tauri::AppHandle) -> Result<(), CommandError> {
    let directory = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("无法解析应用数据目录：{e}"))?;
    open_directory(directory)?;
    let _ = append_log(&app, "INFO", "data_directory_opened", "success");
    Ok(())
}

#[tauri::command]
fn open_log_directory(app: tauri::AppHandle) -> Result<(), CommandError> {
    open_directory(log_directory(&app)?)?;
    let _ = append_log(&app, "INFO", "log_directory_opened", "success");
    Ok(())
}

#[tauri::command]
fn write_client_log(app: tauri::AppHandle, input: ClientLogInput) -> Result<(), CommandError> {
    if !valid_client_log_level(&input.level) || !valid_client_log_event(&input.event) {
        return Err("日志格式无效".into());
    }
    let detail = input
        .detail
        .as_deref()
        .map(sanitize_client_log_detail)
        .unwrap_or_default();
    append_log(&app, &input.level, &input.event, &detail).map_err(CommandError::from)
}

#[tauri::command]
fn clear_logs(app: tauri::AppHandle) -> Result<(), CommandError> {
    diagnostics::clear(&log_directory(&app)?).map_err(CommandError::from)
}
#[tauri::command]
fn list_providers(app: tauri::AppHandle) -> Result<Vec<ProviderSummary>, CommandError> {
    load_data(&app)?
        .providers
        .iter()
        .map(|provider| summary(provider).map_err(CommandError::from))
        .collect()
}
#[tauri::command]
async fn create_provider(
    app: tauri::AppHandle,
    input: CreateProviderInput,
) -> Result<ProviderSummary, CommandError> {
    if input.name.trim().is_empty() {
        return Err("供应商名称不能为空".into());
    }
    let _guard = DATA_WRITE_LOCK.lock().await;
    let mut data = load_data(&app)?;
    if data
        .providers
        .iter()
        .any(|p| p.id == input.id || p.name == input.name.trim())
    {
        return Err("供应商已存在".into());
    }
    let validation = normalize_validation_config(&input.kind, input.validation)?;
    let environment_variable_name = input
        .environment_variable_name
        .as_deref()
        .map(environment_variables::normalize_name)
        .transpose()?
        .flatten();
    let provider = ProviderRecord {
        id: input.id,
        name: input.name.trim().into(),
        abbreviation: input.abbreviation,
        tone: input.tone,
        logo: input.logo,
        kind: input.kind,
        platform_url: input.platform_url.filter(|u| !u.trim().is_empty()),
        environment_variable_name,
        validation,
        keys: vec![],
    };
    let result = summary(&provider)?;
    data.providers.push(provider);
    save_data(&app, &data)?;
    let _ = append_log(&app, "INFO", "provider_created", "success");
    Ok(result)
}
#[tauri::command]
async fn update_provider(
    app: tauri::AppHandle,
    input: UpdateProviderInput,
) -> Result<ProviderSummary, CommandError> {
    let _guard = DATA_WRITE_LOCK.lock().await;
    let mut data = load_data(&app)?;
    if input.name.trim().is_empty() {
        return Err("供应商名称不能为空".into());
    }
    if data
        .providers
        .iter()
        .any(|p| p.id != input.id && p.name == input.name.trim())
    {
        return Err("供应商名称已存在".into());
    }
    let provider = data
        .providers
        .iter_mut()
        .find(|p| p.id == input.id)
        .ok_or("未找到供应商")?;
    apply_provider_update(provider, input)?;
    let result = summary(provider)?;
    save_data(&app, &data)?;
    let _ = append_log(&app, "INFO", "provider_updated", "success");
    Ok(result)
}

fn valid_provider_logo(logo: &str) -> bool {
    const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;
    let Some((media, encoded)) = logo.split_once(',') else {
        return false;
    };
    if encoded.len() > MAX_IMAGE_BYTES.div_ceil(3) * 4 {
        return false;
    }
    let Ok(bytes) = BASE64.decode(encoded) else {
        return false;
    };
    if bytes.len() > MAX_IMAGE_BYTES {
        return false;
    }
    match media {
        "data:image/png;base64" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "data:image/jpeg;base64" => bytes.starts_with(b"\xff\xd8\xff"),
        "data:image/webp;base64" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        _ => false,
    }
}

fn apply_provider_update(
    provider: &mut ProviderRecord,
    input: UpdateProviderInput,
) -> Result<(), String> {
    let next_validation = normalize_validation_config(&provider.kind, input.validation)?;
    let environment_variable_name = input
        .environment_variable_name
        .as_deref()
        .map(environment_variables::normalize_name)
        .transpose()?;
    if provider.kind == "custom" {
        match input.logo_update {
            Some(ProviderLogoUpdate::Replace { data_url }) => {
                if !valid_provider_logo(&data_url) {
                    return Err("供应商图标无效".into());
                }
                provider.logo = Some(data_url);
            }
            Some(ProviderLogoUpdate::Remove) => provider.logo = None,
            None => {}
        }
    }
    let validation_changed = provider.validation != next_validation;
    provider.name = input.name.trim().into();
    provider.platform_url = input.platform_url.filter(|u| !u.trim().is_empty());
    if let Some(environment_variable_name) = environment_variable_name {
        provider.environment_variable_name = environment_variable_name;
    }
    provider.validation = next_validation;
    if validation_changed {
        let validation_supported = key_validation_spec(provider).is_some();
        for key in &mut provider.keys {
            key.status = if validation_supported {
                "untested".into()
            } else {
                "unsupported".into()
            };
            key.check_error_code = None;
        }
    }
    Ok(())
}
#[tauri::command]
async fn delete_provider(app: tauri::AppHandle, provider_id: String) -> Result<(), CommandError> {
    let _guard = DATA_WRITE_LOCK.lock().await;
    let mut data = load_data(&app)?;
    let provider_index = data
        .providers
        .iter()
        .position(|provider| provider.id == provider_id)
        .ok_or("未找到供应商")?;
    let provider = data.providers[provider_index].clone();
    let removed_key_count = provider.keys.len();
    for key in &provider.keys {
        keyring_entry(&key.secret_id)?
            .delete_credential()
            .map_err(|e| format!("无法从系统密钥库删除 API Key：{e}"))?;
    }
    data.providers.remove(provider_index);
    save_data(&app, &data)?;
    let _ = append_log(
        &app,
        "INFO",
        "provider_deleted",
        &format!("key_count={removed_key_count}"),
    );
    Ok(())
}
#[tauri::command]
async fn reorder_providers(
    app: tauri::AppHandle,
    provider_ids: Vec<String>,
) -> Result<(), CommandError> {
    let _guard = DATA_WRITE_LOCK.lock().await;
    let mut data = load_data(&app)?;
    if provider_ids.len() != data.providers.len() {
        return Err("供应商排序数据不完整".into());
    }
    data.providers.sort_by_key(|p| {
        provider_ids
            .iter()
            .position(|id| id == &p.id)
            .unwrap_or(usize::MAX)
    });
    save_data(&app, &data)?;
    let _ = append_log(&app, "INFO", "providers_reordered", "success");
    Ok(())
}
#[tauri::command]
async fn create_api_key(
    app: tauri::AppHandle,
    input: CreateKeyInput,
) -> Result<ApiKeySummary, CommandError> {
    if input.value.trim().is_empty() {
        return Err("API Key 不能为空".into());
    }
    let guard = DATA_WRITE_LOCK.lock().await;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        create_api_key_with_data(&app, input)
    })
    .await
    .map_err(|_| CommandError::from_code("KEYRING_UNAVAILABLE"))?
}

fn create_api_key_with_data(
    app: &tauri::AppHandle,
    input: CreateKeyInput,
) -> Result<ApiKeySummary, CommandError> {
    let mut data = load_data(app)?;
    let provider = data
        .providers
        .iter_mut()
        .find(|p| p.id == input.provider_id)
        .ok_or("未找到供应商")?;
    let validation_supported = key_validation_spec(provider).is_some();
    let id = format!("key-{}", now());
    let key = ApiKeyRecord {
        id: id.clone(),
        provider_id: input.provider_id,
        remark: input.remark.trim().into(),
        secret_id: id,
        status: if validation_supported {
            "untested"
        } else {
            "unsupported"
        }
        .into(),
        check_error_code: None,
    };
    let value = input.value.trim();
    let result = key_summary_with_value(&key, value);
    provider.keys.push(key);
    save_new_key(&result.id, value, || save_data(app, &data))?;
    let _ = append_log(app, "INFO", "api_key_created", "success");
    Ok(result)
}

#[cfg(target_os = "linux")]
use linux_keyring::save_new_key;

#[cfg(not(target_os = "linux"))]
fn save_new_key(
    secret_id: &str,
    value: &str,
    save_metadata: impl FnOnce() -> Result<(), String>,
) -> Result<(), CommandError> {
    let entry = keyring_entry(secret_id)?;
    entry
        .set_password(value)
        .map_err(|_| CommandError::from_code("KEYRING_WRITE_FAILED"))?;
    commit_new_key(save_metadata, || entry.delete_credential().is_ok())
}

fn commit_new_key(
    save_metadata: impl FnOnce() -> Result<(), String>,
    delete_credential: impl FnOnce() -> bool,
) -> Result<(), CommandError> {
    if let Err(error) = save_metadata() {
        if !delete_credential() {
            diagnostics::record(
                "ERROR",
                "credential_rollback_failed",
                "reason=keyring_delete_failed",
            );
        }
        return Err(error.into());
    }
    Ok(())
}

#[tauri::command]
async fn update_api_key(
    app: tauri::AppHandle,
    input: UpdateKeyInput,
) -> Result<ApiKeySummary, CommandError> {
    let _guard = DATA_WRITE_LOCK.lock().await;
    let mut data = load_data(&app)?;
    let key = data
        .providers
        .iter_mut()
        .flat_map(|provider| &mut provider.keys)
        .find(|key| key.id == input.id)
        .ok_or("未找到 API Key")?;
    let next_remark = input.remark.trim().to_string();
    let next_value = input.value.trim();

    if next_value.is_empty() {
        key.remark = next_remark;
        let result = key_summary(key)?;
        save_data(&app, &data)?;
        let _ = append_log(&app, "INFO", "api_key_remark_updated", "success");
        return Ok(result);
    }

    let entry = keyring_entry(&key.secret_id)?;
    let previous_value = entry
        .get_password()
        .map_err(|e| format!("无法读取系统密钥库中的 API Key：{e}"))?;

    entry
        .set_password(next_value)
        .map_err(|e| format!("无法写入系统密钥库：{e}"))?;
    key.remark = next_remark;
    key.status = "untested".into();
    key.check_error_code = None;
    let result = ApiKeySummary {
        id: key.id.clone(),
        provider_id: key.provider_id.clone(),
        remark: key.remark.clone(),
        masked_value: mask(next_value),
        status: key.status.clone(),
        check_error_code: None,
    };

    if let Err(error) = save_data(&app, &data) {
        if entry.set_password(&previous_value).is_err() {
            diagnostics::record(
                "ERROR",
                "credential_rollback_failed",
                "reason=keyring_write_failed",
            );
        }
        return Err(error.into());
    }

    let _ = append_log(&app, "INFO", "api_key_replaced", "success");
    Ok(result)
}
#[tauri::command]
fn copy_api_key(app: tauri::AppHandle, key_id: String) -> Result<(), CommandError> {
    let data = load_data(&app)?;
    let value = key_value(
        data.providers
            .iter()
            .flat_map(|p| &p.keys)
            .find(|k| k.id == key_id)
            .ok_or("未找到 API Key")?,
    )?;
    app.clipboard()
        .write_text(value)
        .map_err(|e| format!("无法写入剪贴板：{e}"))?;
    let _ = append_log(&app, "INFO", "api_key_copied", "success");
    Ok(())
}
#[tauri::command]
async fn set_api_key_environment_variable(
    app: tauri::AppHandle,
    provider_id: String,
    key_id: String,
    variable_name: Option<String>,
    confirmed_overwrite_name: Option<String>,
) -> Result<EnvironmentWriteResult, CommandError> {
    #[cfg(any(windows, target_os = "linux"))]
    {
        let guard = DATA_WRITE_LOCK.lock().await;
        let mut data = load_data(&app)?;
        let provider_index = data
            .providers
            .iter()
            .position(|provider| provider.id == provider_id)
            .ok_or("未找到供应商")?;
        let provider = &data.providers[provider_index];
        let key = provider
            .keys
            .iter()
            .find(|key| key.id == key_id)
            .ok_or("未找到 API Key")?;
        let remember = provider.kind == "custom" && provider.environment_variable_name.is_none();
        let name = provider_environment_variable_name(provider)
            .or_else(|| variable_name.as_deref().filter(|_| remember))
            .map(str::trim)
            .ok_or(if remember {
                "环境变量名称无效"
            } else {
                "当前平台或供应商不支持写入环境变量"
            })?
            .to_owned();
        environment_variables::validate_name(&name)?;
        let secret = key_value(key)?;
        let saved_name = name.clone();
        let (result, _changed) = environment_variables::write(
            name,
            &secret,
            confirmed_overwrite_name.as_deref(),
            || {
                if remember {
                    data.providers[provider_index].environment_variable_name = Some(saved_name);
                    save_data(&app, &data)?;
                }
                Ok(())
            },
        )
        .await?;
        drop(secret);
        drop(guard);
        #[cfg(windows)]
        if _changed {
            environment_variables::notify_change();
        }
        Ok(result)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (
            app,
            provider_id,
            key_id,
            variable_name,
            confirmed_overwrite_name,
        );
        Err("当前平台或供应商不支持写入环境变量".into())
    }
}

#[tauri::command]
async fn remove_api_key_environment_variable(
    app: tauri::AppHandle,
    provider_id: String,
    key_id: String,
    variable_name: String,
) -> Result<(), CommandError> {
    #[cfg(any(windows, target_os = "linux"))]
    {
        let guard = DATA_WRITE_LOCK.lock().await;
        let data = load_data(&app)?;
        let provider = data
            .providers
            .iter()
            .find(|provider| provider.id == provider_id)
            .ok_or("未找到供应商")?;
        let name = provider_environment_variable_name(provider)
            .filter(|name| environment_variables::same_name(name, &variable_name))
            .ok_or("用户环境变量已被其他程序修改")?;
        let key = provider
            .keys
            .iter()
            .find(|key| key.id == key_id)
            .ok_or("未找到 API Key")?;
        let secret = key_value(key)?;
        let _removed = environment_variables::remove(name, &secret).await?;
        drop(secret);
        drop(guard);
        #[cfg(windows)]
        if _removed {
            environment_variables::notify_change();
        }
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (app, provider_id, key_id, variable_name);
        Err("当前平台或供应商不支持写入环境变量".into())
    }
}

#[tauri::command]
async fn get_provider_environment_status(
    app: tauri::AppHandle,
    provider_id: String,
) -> Result<ProviderEnvironmentStatus, CommandError> {
    #[cfg(any(windows, target_os = "linux"))]
    {
        let _guard = DATA_WRITE_LOCK.lock().await;
        let data = load_data(&app)?;
        let provider = data
            .providers
            .iter()
            .find(|provider| provider.id == provider_id)
            .ok_or("未找到供应商")?;
        let Some(name) = provider_environment_variable_name(provider) else {
            return Ok(ProviderEnvironmentStatus::default());
        };
        let value = environment_variables::read(name).await?;
        provider_environment_status(provider, value, key_value)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (app, provider_id);
        Ok(ProviderEnvironmentStatus::default())
    }
}

#[tauri::command]
async fn delete_api_key(app: tauri::AppHandle, key_id: String) -> Result<(), CommandError> {
    let _guard = DATA_WRITE_LOCK.lock().await;
    let mut data = load_data(&app)?;
    let provider = data
        .providers
        .iter_mut()
        .find(|provider| provider.keys.iter().any(|key| key.id == key_id))
        .ok_or("未找到 API Key")?;
    let key_index = provider
        .keys
        .iter()
        .position(|key| key.id == key_id)
        .ok_or("未找到 API Key")?;
    let secret_id = provider.keys[key_index].secret_id.clone();
    keyring_entry(&secret_id)?
        .delete_credential()
        .map_err(|e| format!("无法从系统密钥库删除 API Key：{e}"))?;
    provider.keys.remove(key_index);
    save_data(&app, &data)?;
    let _ = append_log(&app, "INFO", "api_key_deleted", "success");
    Ok(())
}
#[tauri::command]
async fn check_provider_keys(
    app: tauri::AppHandle,
    provider_id: String,
) -> Result<Vec<ApiKeySummary>, CommandError> {
    let _guard = DATA_WRITE_LOCK.lock().await;
    let mut data = load_data(&app)?;
    let provider = data
        .providers
        .iter_mut()
        .find(|p| p.id == provider_id)
        .ok_or("未找到供应商")?;
    let Some(validation_spec) = key_validation_spec(provider) else {
        diagnostics::record(
            "INFO",
            "api_key_validation_skipped",
            &format!("provider_id={provider_id} reason=unsupported"),
        );
        for key in &mut provider.keys {
            key.status = "unsupported".into();
            key.check_error_code = None;
        }
        let result = provider
            .keys
            .iter()
            .map(key_summary)
            .collect::<Result<Vec<_>, _>>()?;
        save_data(&app, &data)?;
        return Ok(result);
    };
    let resolved = match resolve_validation_endpoint(&validation_spec).await {
        Ok(resolved) => resolved,
        Err(error_code) => {
            diagnostics::record(
                "WARN",
                "api_key_validation_failed",
                &format!("provider_id={provider_id} stage=resolve reason={error_code}"),
            );
            for key in &mut provider.keys {
                key.status = "error".into();
                key.check_error_code = Some(error_code.into());
            }
            let result = provider
                .keys
                .iter()
                .map(key_summary)
                .collect::<Result<Vec<_>, _>>()?;
            save_data(&app, &data)?;
            return Ok(result);
        }
    };
    let client = validation_client(&resolved)?;
    for key in &mut provider.keys {
        let value = key_value(key)?;
        let outcome = validate_key(&client, &validation_spec, &value, &provider_id, &key.id).await;
        key.status = outcome.status.into();
        key.check_error_code = outcome.error_code.map(str::to_string);
    }
    let result = provider
        .keys
        .iter()
        .map(key_summary)
        .collect::<Result<Vec<_>, _>>()?;
    let valid_count = result.iter().filter(|key| key.status == "valid").count();
    let invalid_count = result.iter().filter(|key| key.status == "invalid").count();
    let error_count = result.iter().filter(|key| key.status == "error").count();
    save_data(&app, &data)?;
    let _ = append_log(
        &app,
        "INFO",
        "api_keys_checked",
        &format!(
            "total={} valid={} invalid={} error={}",
            result.len(),
            valid_count,
            invalid_count,
            error_count
        ),
    );
    Ok(result)
}

#[tauri::command]
async fn check_api_key(
    app: tauri::AppHandle,
    provider_id: String,
    key_id: String,
) -> Result<ApiKeySummary, CommandError> {
    let _guard = DATA_WRITE_LOCK.lock().await;
    let mut data = load_data(&app)?;
    let provider = data
        .providers
        .iter_mut()
        .find(|provider| provider.id == provider_id)
        .ok_or("未找到供应商")?;
    let validation_spec = key_validation_spec(provider);
    let key = provider
        .keys
        .iter_mut()
        .find(|key| key.id == key_id)
        .ok_or("未找到 API Key")?;
    let Some(validation_spec) = validation_spec else {
        diagnostics::record(
            "INFO",
            "api_key_validation_skipped",
            &format!("provider_id={provider_id} reason=unsupported"),
        );
        key.status = "unsupported".into();
        key.check_error_code = None;
        let result = key_summary(key)?;
        save_data(&app, &data)?;
        return Ok(result);
    };
    let resolved = match resolve_validation_endpoint(&validation_spec).await {
        Ok(resolved) => resolved,
        Err(error_code) => {
            diagnostics::record(
                "WARN",
                "api_key_validation_failed",
                &format!("provider_id={provider_id} stage=resolve reason={error_code}"),
            );
            key.status = "error".into();
            key.check_error_code = Some(error_code.into());
            let result = key_summary(key)?;
            save_data(&app, &data)?;
            return Ok(result);
        }
    };
    let value = key_value(key)?;
    let client = validation_client(&resolved)?;
    let outcome = validate_key(&client, &validation_spec, &value, &provider_id, &key.id).await;
    key.status = outcome.status.into();
    key.check_error_code = outcome.error_code.map(str::to_string);
    let result = ApiKeySummary {
        id: key.id.clone(),
        provider_id: key.provider_id.clone(),
        remark: key.remark.clone(),
        masked_value: mask(&value),
        status: key.status.clone(),
        check_error_code: key.check_error_code.clone(),
    };
    save_data(&app, &data)?;
    let _ = append_log(
        &app,
        "INFO",
        "api_key_checked",
        &format!("status={}", result.status),
    );
    Ok(result)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    diagnostics::install_panic_hook();
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init());
    if AUTOMATIC_UPDATES_ENABLED {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }
    builder
        .setup(|app| {
            match log_directory(app.handle()) {
                Ok(directory) => {
                    diagnostics::init(directory, &app.package_info().version.to_string())
                }
                Err(_) => diagnostics::record(
                    "ERROR",
                    "logging_unavailable",
                    "reason=data_directory_unavailable",
                ),
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            load_app_settings,
            save_app_settings,
            get_app_info,
            check_for_updates,
            install_update,
            open_data_directory,
            open_log_directory,
            write_client_log,
            clear_logs,
            list_providers,
            create_provider,
            update_provider,
            delete_provider,
            reorder_providers,
            create_api_key,
            update_api_key,
            copy_api_key,
            set_api_key_environment_variable,
            remove_api_key_environment_variable,
            get_provider_environment_status,
            delete_api_key,
            check_api_key,
            check_provider_keys
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|error| {
            diagnostics::record("ERROR", "application_failed", &format!("cause={error:?}"));
            std::process::exit(1);
        });
}
