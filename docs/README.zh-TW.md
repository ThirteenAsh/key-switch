<div align="center">
  <img src="./assets/key-switch-banner.png" alt="Key Switch 產品圖片" width="960" />
</div>

<p align="center">
  <a href="../README.md">简体中文</a> · <a href="./README.en.md">English</a> · <strong>繁體中文</strong> · <a href="./README.ja.md">日本語</a>
</p>

<h1 align="center">Key Switch</h1>

<p align="center">
  <strong>輕量、安全的本地 API Key 管理桌面應用程式</strong><br />
  集中管理不同服務商的 API Key，記錄用途備註，檢查可用狀態，並在需要時複製或一鍵將 API Key 寫入環境變數。
</p>

<p align="center">
  <a href="https://github.com/ThirteenAsh/key-switch/actions/workflows/ci.yml">
    <img src="https://github.com/ThirteenAsh/key-switch/actions/workflows/ci.yml/badge.svg" alt="CI 狀態" />
  </a>
  <a href="https://github.com/ThirteenAsh/key-switch">
    <img src="https://img.shields.io/github/stars/ThirteenAsh/key-switch?style=flat-square&label=stars" alt="GitHub Stars" />
  </a>
  <a href="https://github.com/ThirteenAsh/key-switch/network/members">
    <img src="https://img.shields.io/github/forks/ThirteenAsh/key-switch?style=flat-square&label=forks" alt="GitHub Forks" />
  </a>
  <img src="https://img.shields.io/badge/version-1.2.1-f59e0b?style=flat-square" alt="版本 1.2.1" />
  <img src="https://img.shields.io/badge/Tauri-2-24c8db?style=flat-square&logo=tauri&logoColor=white" alt="Tauri 2" />
  <img src="https://img.shields.io/badge/Vue-3-42b883?style=flat-square&logo=vuedotjs&logoColor=white" alt="Vue 3" />
  <img src="https://img.shields.io/badge/Rust-2021-f46623?style=flat-square&logo=rust&logoColor=white" alt="Rust 2021" />
</p>

## 專案說明

*你是否也因為服務商在首次建立 API Key 後便無法再次複製，導致密鑰難以統一管理而困擾？又是否因為 API 來自不同服務商，查找起來十分不便？開發時還得手動將 API Key 寫入環境變數嗎？*

Key Switch 是一個本地 API Key 管理桌面應用程式，用於集中管理不同服務商的 API Key、記錄用途備註、檢查可用狀態，並在需要時複製密鑰或一鍵將 API Key 寫入環境變數。

主頁左側選取供應商，右側管理對應 Key，支援拖曳排序與 Key 搜尋；設定依一般、資料與日誌、關於分類，支援四種介面語言及淺色、深色和跟隨系統主題。

> 開發框架為 Tauri 2 + Vue 3 + Rust + Vite，旨在提供輕量、快速、安全的跨平台桌面應用程式。

#### 下載

[下載最新版本](https://github.com/ThirteenAsh/key-switch/releases)

#### 二次開發文件

[查看開發文件](./development.zh-TW.md)

#### 開源授權與協助

MIT，歡迎提交 Issue 與 Pull Request。
