# Contributing — bytechainx/ode-core

- 遵循 `ZoneCNH/workspace` 全局治理规范（GitHub First · GitLab CI/CD Only · Verified Before Push，[DDR-048](https://github.com/ZoneCNH/workspace)）。
- 所有修改须在隔离 worktree 与特性分支进行，并满足 `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 与 `cargo deny check`。
- 禁止在生产源码中使用 `unwrap()`、`expect()`、`panic!()`、`todo!()` 或 `unimplemented!()`。
