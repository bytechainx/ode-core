# Changelog — bytechainx/ode-core

本文件记录 `bytechainx/ode-core` 的用户可见变更，格式遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循 [Semantic Versioning](https://semver.org/lang/zh-CN/)。

## [Unreleased]

## [0.1.0] - 2026-12-10

### 新增

- 初始化 ODE v2.0 生产级 Rust canonical core（`OD-5`）：落地 `canonical`（`ode-canonical-json-v1` Unicode 码点序）、`decimal`（任意精度精确比较）、`ast`（五态类型化规则求值器）、`lock`（语义锁钉住校验）与 `kline`（C-04 七字段、四态 `Finality` 与 6 条 OHLC/Volume 运行边界不变量），全量通过 `ode-v2-core.golden.json` 跨语言黄金向量对拍（`CV-01..CV-04`、`AST-01..AST-08`）。
- 补齐 `kline` v2 有符号 epoch 校验与边界回归测试，以及 `.ohmyrust` 与 BeautifulRust `[lints.rust]` / `[lints.clippy]`（pedantic + 零 panic 强拒）基线配置。

### 变更

- 迁移 GitLab CI 至 `xhyperium/workspace` 正式模板 `governance.yml` + `rust-v2.1.yml`（合并 fmt/clippy/test/doctest/doc 作业并复用 `MSRV=1.88` 校验与 `GITIGNORE-001` 门禁，模板 ref 演进至 `8e44a54bdd`）。
- 升级 `Cargo.lock` 中 `serde_json` 至 `1.0.157`（响应 `RUSTSEC-2026-0649/0650`）并按 BeautifulRust 基线清零全部 clippy / rustdoc 告警。

### 修复

- 消除 `ast` 整数取反处理 `i64::MIN` 时的潜在 panic 路径。
