## Key Switch v{{VERSION}}

Key Switch 是一款本地 API Key 管理桌面应用。v{{VERSION}} 将环境变量管理扩展到具有 systemd 用户会话的 Linux。

### 改进

- Linux 版可检测、写入、覆盖和移除 systemd 用户会话中的 Key。由该用户服务管理器启动的新进程继承变量。
- 新增内置供应商时直接使用预设变量名，可在编辑页面调整。

### 下载

请在本 Release 的 **Assets** 中下载对应系统的安装包。`Source code` 与 macOS 的 `.app.tar.gz` 不适用于普通安装。

#### Windows（x64）

- 推荐下载 `Key.Switch_{{VERSION}}_x64_en-US.msi`。
- 也可下载 `Key.Switch_{{VERSION}}_x64-setup.exe`；两者任选其一安装。
- 当前版本尚未进行代码签名。如 Windows SmartScreen 提示风险，请先确认文件来自本 Release 页面，再选择“更多信息”→“仍要运行”。

#### macOS

- **Apple Silicon（M1 / M2 / M3 / M4）**：下载 `Key.Switch_{{VERSION}}_aarch64.dmg`。
- **Intel Mac**：下载 `Key.Switch_{{VERSION}}_x64.dmg`。
- 打开 `.dmg` 后，将 Key Switch 拖入“应用程序（Applications）”文件夹。
- 当前版本尚未进行 Apple 公证或签名。如系统阻止打开，请先确认文件来自本 Release 页面，再在“系统设置 → 隐私与安全性”中选择“仍要打开”。

#### Linux（x86_64 / amd64）

- **Ubuntu / Debian**：下载 `Key.Switch_{{VERSION}}_amd64.deb`，可使用系统软件安装器打开。
- **Fedora / RHEL / openSUSE**：下载 `Key.Switch-{{VERSION}}-1.x86_64.rpm`，可使用系统软件安装器打开。
- **其他 Linux 发行版**：下载 `Key.Switch_{{VERSION}}_amd64.AppImage`，赋予执行权限后运行：

  ```bash
  chmod +x Key.Switch_{{VERSION}}_amd64.AppImage
  ./Key.Switch_{{VERSION}}_amd64.AppImage
  ```

### 反馈

欢迎通过 GitHub Issues 提交问题、建议和使用反馈。
