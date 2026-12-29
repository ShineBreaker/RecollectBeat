# 导入动画格式（`.anim.json`）

动画归档是玩家导入素材的一部分：皮肤包 ZIP 里可携带 `anim/<名>.anim.json` 与
`anim/textures/<名>/*.png`，格式由 `crates/rbafp` 定义与求值，网页端动画检查器
（`viewer/www/anim.html`）与游戏内播放共用同一运行时。

## 1. 归档布局

```
anim/
 <archive>.anim.json 一个归档的场景与标签数据
 textures/<archive>/<name>.png 该归档引用的位图纹理
```

本地开发时同一布局也可出现在数据根的 `anim/` 下（见 `docs/assets.md` §4）。

## 2. IR 结构（`ir_version: 1`）

顶层（`AnimPackage`，未知字段拒绝）：

| 字段 | 类型 | 说明 |
|---|---|---|
| `ir_version` | u32 | 当前只接受 `1` |
| `archive` | string | 归档名，与文件名（去掉 `.anim.json`）对应 |
| `source_sha256` | string? | 来源指纹（可选） |
| `scenes` | Scene[] | 场景列表 |
| `warnings` | string[] | 导出/导入告警（可选） |

`Scene`：`name` / `exported_name`、`fps`、`rect`（画布矩形）、`width` / `height`、
`background_color`（可选）、`labels`（标签名 → 帧号）、`frames`（帧区间表）、
`tags`（绘制标签序列）、`shapes`（矢量形状表）。

标签以 `kind` 判别（`shape`、`define_sprite`、`place_object`、`transform`、触发器等，
完整定义见 `crates/rbafp/src/ir.rs` 的 `IrTag`）：放置对象带矩阵、颜色、比例与可见性；
更新型放置继承上一步的变换。帧推进按场景 `fps` 与逻辑步长求值，逻辑与渲染帧率解耦：
同一输入在不同刷新率下得到同一判定日志，渲染层只在步内做插值。

## 3. 渲染契约

- 纹理按角色/名从 `textures/<archive>/` 取位图；缺失纹理时该对象跳过绘制，不整场景失败。
- 矢量形状按 `shapes` 表绘制，颜色/alpha 由标签的颜色部分调制。
- 标签名（`labels`）供宿主按语义跳转（如界面片段的播放入口），网页检查器可枚举全部场景与标签。
- 屏幕上的实例按场景绘制顺序播放。渲染合批只合并同一连续段中采样到同一帧的实例，不跨过普通对象、其他动画段或其他采样帧合并，以保留遮挡层级。

## 4. 与导入的边界

- 归档只在玩家设备/浏览器内加载，仓库不携带任何动画归档数据；
- 导入时按 §1 布局校验路径（拒绝绝对路径与 `..` 段），Android 按归档隔离解析错误，缺少必需纹理的剪辑不安装并报告。
- 在[皮肤工坊](skin-format.md)中，绑定键包含包 ID、归档与场景。宿主只编译选中的角色，同名归档互不覆盖。动态量表由外层 HUD 取样；场内特效可选择平面、直立、正交屏幕或直立文字投影。
