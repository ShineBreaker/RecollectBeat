# 与原版街机逐帧对拍

> 对象：REFLEC BEAT 悠久のリフレシア，数据版本 `MBR:J:A:A:2019121100`。
> 原版采样：RecollectBeat 本地 fixture 的 run4（60 Hz 限帧局）。
> 网页端：Chromium headless + SwiftShader WebGL2，`rbviewer-web` 的 wasm 构建。
> 最后核对：2026-11-24。

## 1. 数据来源

run4 是原版在容器桌面里以 60.00 圈/秒运行的一局，采样器逐帧读取活动对象记录（见 RecollectBeat
`docs/tech-profile.md` 5.2、K74）。fixture 由 `worker/m2core/export_fixtures.py` 导出，**不随仓库提交**：

| 项 | 值 |
|---|---|
| 曲目/谱面 | `2l01_zankokunatenshi_b.json`，226 个对象 |
| 谱面长度 | 93,940 ms；对象 starttime 380…91,479 ms |
| 装载种子 | `0x6b04d9dc`（原版 `sheet+0xa4`） |
| `player_side` | 0 |
| 采样帧 | 5,446 个唯一帧，帧号 22…5,502 |
| 对象位置观测 | 32,862 条 |
| 其中已判定行（`judged19c != 0`） | 166 条（探针注入与对面 CPU 命中的判定状态） |
| 未判定行 | 32,696 条 |

网页端读取 fixture 目录里的同一份 JSON（与全量语料中的同名文件 SHA-256 相同：
`9139b30868b95a54…`），用同一 seed、同一 `player_side`、`show_opponent=true`、Game 模式运行。

## 2. 两种检查

浏览器调用 `Viewer::validate_capture`，在 wasm 内运行 `rbviewer_core::Playback::compare_capture`。
它同时做两级检查：

### 2.1 路线级（模型一致性）

对每条观测使用采样器自己的 `c0m`（路线目标时间）和 `counter`，按谱面字段重建路线并积分
（与 RecollectBeat 的 `crates/rbsim/tests/motion_real.rs` 完全相同的方法），再与街机像素比较。
这是路线/速度/等待/步进模型的判据，不受原版渲染循环偶尔 0/2 步的影响。

| 分类 | 条数 |
|---|---:|
| 精确 | 25,767 |
| 晚一步 | 235 |
| 早一步 | 0 |
| 一像素 | 0 |
| 等待位置（入场点） | 6,860 / 6,860 |
| **无法解释** | **0** |

运动观测共 26,002 条，精确率 **99.10%**；235 条晚一步是采样器在对象步进与像素写入之间的已知读取
竞态，下一帧会补上两步。结果与原生 `rbsim` 的 `motion_real` 测试逐项相同。

### 2.2 同帧直接比较（渲染帧对齐）

把每条观测的帧号直接映射到 `Playback` 的逻辑步，取该步的场景位置：

| 分类 | 条数 | 说明 |
|---|---:|---|
| 精确 | 31,840 | 97.38% |
| 晚一步 | 442 | 场景的前一步等于街机位置 |
| 早一步 | 14 | 场景的后一步等于街机位置 |
| 一像素 | 61 | 浮点/取整差 |
| 缺失 | 198 | 该对象在前后三步都不在场景里（生成/判定/删除边缘） |
| 无法解释 | 141 | 两像素左右的偏差，全部可由路线级检查解释 |
| 已判定行 | 166 | 原版判定/命中状态，不参与同帧存在性检查 |

未判定行的“精确或一步内/一像素内”合计 **98.96%**（32,357 / 32,696）；141 条两像素偏差占 0.43%。

## 3. 为什么同帧不是 100%

1. **原版自身的步进抖动。** run4 的对象步进/计数器帧为 1 次的占 99.84%，另有 0 次 46 帧、2 次 5 帧
   （K74 原始记录）。因此原版某些帧的 `c0` 比干净 60 Hz 步进多 1；同一帧上对象位置会落在模拟两步
   之间，形成约 2 px 的差异。用采样器自己的 `c0m`/`counter` 重建路线后，这些行全部精确（路线级 0
   条无法解释）。
2. **生成/判定/删除边缘。** run4 含 104 次触摸注入和对面 CPU 的判定，166 条观测已处于判定状态；本工具
   不重放这些触摸，因此对象在场景中的存在/删除时刻不可能与这一局逐帧相同。路线级位置检查仍然覆盖
   它们。
3. **设计契约。** 模拟核心按 F17 固定每帧一步，不跟随渲染循环；正式游戏也不会复刻原版在这台机器
   上的 0/2 步抖动。把这种抖动当作规则去模拟，会破坏帧率无关性。

因此结论分两层：

- **规则/运动模型：完全一致。** 26,002 条运动观测全部有解释（99.10% 精确 + 0.90% 已知一步竞态），
  6,860 条等待观测全部在入场点，0 条无法解释；与原生核心逐项相同。
- **按帧渲染：98.96% 在一步或一像素内。** 剩余 0.43%（141 条）是原版渲染循环调度造成的两像素级
  差异，不是对象路线或时序规则差异；0/2 步的原始记录本身不具备可复现的规则性。

## 4. 复现

```sh
# 原生核心
RB_FIXTURE_DIR=/path/to/RecollectBeat/.agents/workfile/worker/m2core/fixtures \
  cargo test -p rbviewer-core --test arcade -- --nocapture

# 浏览器（wasm）
scripts/build.sh
RB_FIXTURE_DIR=/path/to/RecollectBeat/.agents/workfile/worker/m2core/fixtures \
  node tests/browser.mjs
```

`tests/browser.mjs` 会：

1. 把 `synthetic.json` 和 fixture 谱面复制到临时目录（不写仓库）；
2. 启动只读开发服务器与 headless Chromium（SwiftShader WebGL2）；
3. 跑合成谱面的哈希/回放测试；
4. 加载 run4 谱面、设置 seed/side/opponent，调用 `validate_capture` 与上表逐项核对；
5. 截图写入 `tests/output/`（gitignored）。

`crates/rbviewer-core/tests/arcade.rs` 钉死了上表的路线级与同帧数字。数字变化必须重跑原版采样
或明确说明是规则修订，不能静默更新。

## 5. 其他真实数据

- 全量语料 2,315 张：`RB_CHART_DIR=… cargo test -p rbviewer-core --test playback` 抽样 3 张，
  均解析、跑完并产生判定哈希。
- 浏览器实测 2,200 对象的 `4t96_v2_w.json`：载入约 315 ms、整曲 131 ms；wasm 哈希
  `0xd8e04be39c4669aa` 与原生 `rbviewer-hash` 相同。该检查证明 wasm 大谱面路径与原生一致。
