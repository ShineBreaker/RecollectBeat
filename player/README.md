# RecollectBeat Player（Android）

Android 游玩客户端。Kotlin + Jetpack Compose（Material 3 Expressive）做应用壳，Rust 负责游玩区渲染
（`crates/rbandroid` → `rbrender`）与后续的游玩逻辑（`rbviewer-core` / `rbsim`）。

当前状态：里程碑 **A0 骨架**已完成——Compose 壳、JNI 桥、`ANativeWindow` → wgpu（Vulkan）surface、
`AChoreographer` 渲染线程在 Waydroid 上跑通，游玩区背景由 Rust 画出。

## 构建

```sh
cd player
./gradlew :app:assembleDebug      # 含 Rust 交叉编译（需要 ANDROID_HOME 与仓库内 Rust 工具链）
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

工具链版本、网络镜像、Waydroid 验证步骤与 JNI 契约见 [AGENTS.md](AGENTS.md)。
