# 副判定线与判定点渲染规格（待实施）

本文档固化"副判定线/判定点向原版对齐"的调研结论与实施路径，防止会话上下文丢失后断链。
状态：**规格已定，未实施**。实施时以本文为准，完成后删除或改写为事实文档。

## 原版事实（真机截图观察）

- 每半场一条**副判定线**（aux line，本地侧 y=871、对手侧 y=431），亮蓝/粉色霓虹横线。
- 线上有**大圆环判定点**（外径约 40-50px 视觉量级），位置在 x≈128 与 x≈640（即第 0、第 6
  两条 96px 车道的中心）。截图里低难度只有**两个**圆环；原版街机视频里高难度有更多。
- **未知**：圆环数量/激活状态由什么决定（难度？谱面用到的目标点集合？），需要一轮原版
  采样验证（观察不同难度进歌瞬间的圆环数与位置）后才能写死逻辑。**不得猜**。
- 圆环是判定点位置的**入场提示**：对象沿折线飞向判定线，入场侧的落点在这些 x 上。

## 现状（我们的实现）

- `crates/rbrender/src/renderer/background.rs`：aux 线画成 1.5px 细线 + 128/384/640 三个
  14px 小方块，无论是否有 skin 都是这个 fallback 绘制——**与原版视觉差距很大**。
- skin atlas 角色现有 `judge_line_local/opponent`、`judge_bg_local/opponent`（line_red/blue
  系列 SVG），**没有**副判定线专用精灵；`top_assist_bg/top_assist_line` 角色位已预留但为
  None（原版 READY 屏 TOP 辅助也用同一套圆环视觉，可复用）。
- 网页端与 Android 共用 rbrender 的 background 模块——**改一处，两端自动对齐**。

## 实施路径（按序）

1. `assets/skin/sprites/` 新增两个 SVG：
   - `sub_line_red.svg` / `sub_line_blue.svg`：798×8 霓虹横线（两端半透明渐隐，参考
     line_red.svg 的做法但颜色用 cyan/blue 系，对手/本地同形不同色或同色——**未知，
     先同色蓝，标注待采样确认**）。
   - `sub_ring.svg`：48×48 双环圆（外环 2px 亮青、内环 1px、中心 4px 实心点），单色系，
     渲染时 tint。
2. `assets/skin/pack.py` 的角色映射加：`sub_line` → 新 SVG、`sub_ring` → 新 SVG；
   `python3 assets/skin/pack.py` 重建 atlas（产物入 assets/skin/）。
3. `background.rs`：有 skin 时副判定线用 `sub_line` 精灵画，并在 x=128/384/640（**暂定
   三个全画，标注：数量与激活逻辑未知，待采样**）叠 `sub_ring` 精灵；无 skin 保持现状。
4. 原版采样（`.agents/workfile/main/runtime/` 容器）：不同难度进歌截帧，确认圆环数与 x
   集合，回来修正第 3 步的数量逻辑，并把结论补进 `docs/tech-profile.md`。

## 边界

- 这是纯渲染改动，不触碰判定（判定在 rbsim，与视觉无关）。
- web 端验证用 viewer 对拍流程；Android 端 Waydroid 截图核对。
