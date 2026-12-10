<div align="center">
  <img src="./assets/key-switch-banner.png" alt="Key Switch 製品イメージ" width="960" />
</div>

<p align="center">
  <a href="../README.md">简体中文</a> · <a href="./README.en.md">English</a> · <a href="./README.zh-TW.md">繁體中文</a> · <strong>日本語</strong>
</p>

<h1 align="center">Key Switch</h1>

<p align="center">
  <strong>軽量で安全なローカル API Key 管理デスクトップアプリ</strong><br />
  複数のプロバイダーの API Key を一元管理し、用途メモの記録、利用可否の確認、必要なときのコピー、環境変数へのワンクリック設定を行えます。
</p>

<p align="center">
  <a href="https://github.com/ThirteenAsh/key-switch/actions/workflows/ci.yml">
    <img src="https://github.com/ThirteenAsh/key-switch/actions/workflows/ci.yml/badge.svg" alt="CI ステータス" />
  </a>
  <a href="https://github.com/ThirteenAsh/key-switch">
    <img src="https://img.shields.io/github/stars/ThirteenAsh/key-switch?style=flat-square&label=stars" alt="GitHub Stars" />
  </a>
  <a href="https://github.com/ThirteenAsh/key-switch/network/members">
    <img src="https://img.shields.io/github/forks/ThirteenAsh/key-switch?style=flat-square&label=forks" alt="GitHub Forks" />
  </a>
  <img src="https://img.shields.io/badge/version-1.2.1-f59e0b?style=flat-square" alt="バージョン 1.2.1" />
  <img src="https://img.shields.io/badge/Tauri-2-24c8db?style=flat-square&logo=tauri&logoColor=white" alt="Tauri 2" />
  <img src="https://img.shields.io/badge/Vue-3-42b883?style=flat-square&logo=vuedotjs&logoColor=white" alt="Vue 3" />
  <img src="https://img.shields.io/badge/Rust-2021-f46623?style=flat-square&logo=rust&logoColor=white" alt="Rust 2021" />
</p>

## プロジェクト概要

*API Key が発行時にしか表示されず、あとから確認できなくて困ったことはありませんか？複数のプロバイダーに Key が分散し、必要なものを見つけにくいと感じていませんか？開発時に API Key を手動で環境変数に設定するのが面倒だと感じていませんか？*

Key Switch は、さまざまなプロバイダーの API Key を一元管理するローカルデスクトップアプリです。用途メモの記録、利用可否の確認、必要なときのコピーに加え、API Key をワンクリックで環境変数に設定できます。

左側のサイドバーでプロバイダーを選び、右側で対応する Key を管理できます。ドラッグによる並べ替えと Key 検索に対応しています。設定は一般、データとログ、アプリ情報に分類され、4 つの表示言語とライト、ダーク、システム連動のテーマを選べます。

> Tauri 2、Vue 3、Rust、Vite を使用し、軽量・高速・安全なクロスプラットフォームのデスクトップ体験を目指しています。

#### ダウンロード

[最新リリースをダウンロード](https://github.com/ThirteenAsh/key-switch/releases)

#### 開発ドキュメント

[開発ガイドを読む（English）](./development.en.md)

#### ライセンスとサポート

MIT ライセンスで公開しています。Issue や Pull Request を歓迎します。
