# Changelog — bytechainx/ode-core

## [Unreleased]

- 初始化 ODE v2.0 生产级 Rust canonical core（`OD-5`）：落地 `canonical`（`ode-canonical-json-v1` Unicode 码点序）、`decimal`（任意精度精确比较）、`ast`（五态类型化规则求值器）、`lock`（语义锁钉住校验）与 `kline`（C-04 七字段、四态 `Finality` 与 6 条 OHLC/Volume 运行边界不变量），全量通过 `ode-v2-core.golden.json` 跨语言黄金向量对拍（`CV-01..CV-04`、`AST-01..AST-08`）。
