# ode-core

ODE v2.0 生产级 Rust canonical semantic core（依据 `OD-5` Owner 授权独立建仓，本地检出路径 `infra/ode-core/`）。

## 职责边界

- `canonical`: `ode-canonical-json-v1` 确定性规范化（Unicode 码点序）与 SHA-256 摘要，与元仓黄金向量 `ode-v2-core.golden.json`（`CV-01..CV-04`）逐字节等价。
- `decimal`: 任意精度十进制精确解析与比较（拒绝 JSON 浮点近似）。
- `ast`: 五态类型化规则 AST 求值器（`PASS` / `FAIL` / `UNKNOWN` / `ERROR` / `NOT_APPLICABLE`），支持 Kleene 三值逻辑、单位严格相等、操作符白名单与深度/操作预算（对齐 `AST-01..AST-08`）。
- `lock`: 下游运行仓消费的受管域 `SemanticLockPin` 精确版本与 SHA-256 摘要校验（禁止 `latest`）。
- `kline`: Binance Spot Kline 试点 C-04 七字段身份派生、四态 `Finality` 独立维度及 6 条 OHLC/Volume 运行边界不变量。

## 安装（Git 依赖）

本仓库不执行 `cargo publish`，仅通过精确 `git` + `rev` 依赖引用：

```toml
ode-core = { version = "0.1.0", git = "https://github.com/bytechainx/ode-core.git", rev = "<pinned-sha>" }
```

## 验证

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```
