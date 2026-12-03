# Changelog

All notable changes to RecollectBeat are documented in this file. The Android release CI reads
the entry matching the pushed tag and publishes it as the GitHub release body.

格式约定：每个版本一节 `## [vX.Y] - YYYY-MM-DD`，CI 按 tag 名精确匹配提取。

## [v0.6.0] - 2026-12-03

### 外部音效、判定字幕与精调

#### 外部音效体系

- `files/sfx/hit/` 打击音家族：目录即家族（just/great/good 变体，缺档回退 just），单文件快捷三档同音
- `files/sfx/ui/` 界面音效按逻辑键覆盖（select/confirm/back/…），原版系统音全量导出至 `sfx/ref/` 备用
- 长按音效链：长音头放 long_on、按住期间循环 long_loop（键控循环声部，回绕无缝）、尾收 long_end；原版 long 音全局唯一，其他家族回退 default1 的副本
- 开关链（SwitchLong）节点回放分级打击音
- 音效选择器点选即试听
- SAF 导入音效压缩包（菜单「导入音效压缩包」）

#### 判定字幕

- 保持期间 KEEP 字幕常驻显示（长条与开关链），松开或断掉即消失
- 判定文字改 26 逻辑 px 基础字号，锚定判定区正中（上下等距），去除上浮动画
- 修复字号换算链：逻辑像素乘 scale 已是物理像素，直接喂 .sp 会被 density 二次放大——这正是手机上字太大的根因
- 设置新增「判定文字大小」「判定文字位置」滑杆

#### HI-SPEED 精调

- READY 面板步进器：点按 ±0.1（原版粒度）、长按 ±0.5；面板标注提示
- 设置滑杆改 0.1 步进
- 修复步进器算术 bug：`.coerceAtMost` 换行绑定到字面量导致上限失效（×2.4 一点变 ×7.3）

#### 其他修复

- 「跳过 READY 面板」开关移入设置页——原开关只在面板自身里，勾选后永远找不回来
- 循环声部边界帧爆音修复（回绕前置到混音之前）

## [v0.5] - 2026-12-03

### Android 客户端首个可玩版本

第一个端到端可玩的 Android 客户端：Kotlin + Compose 外壳，Rust 核心（rbsim/rbrender/rbtime/rbaudio）
经 JNI 驱动 60Hz 定步长游玩会话。

#### 游玩核心

- wgpu 渲染管线平台无关化，web 与 Android 共用同一份 `rbrender`（街机对拍场景哈希逐位一致）
- 宽优先底对齐布局：判定线尺寸最大化，宽屏只裁顶部死区
- 完整对象渲染：长条/滑条/开关链/金 note/顶部 note/同时押金环与光晕
- 判定文字锚定判定区（判定线与判定点环之间），单行不折行
- 触摸输入：`AMotionEvent` 纳秒时间戳直通判定引擎，双人模式上下半各自镜像判定窗
- 音频：Vorbis 解码+混音，DAC 锚点时钟模型，打击音/正解音独立开关与音量
- 暂停菜单：画面变暗+继续/重试/返回，返回键与后台切换语义统一

#### 界面

- 选曲/详情/设置/结算全套界面，Material 3 Expressive + 自绘街机皮肤
- 全局霞鹜新致宋衬线字体（IPA 许可，JIS X 0208 子集 1.6MB）
- 两级皮肤：设备本地原版导出优先，内置自绘集兜底；自绘与原版共享同一套几何坐标
- READY 面板：曲目信息/HI-SPEED 步进/カラーセレクト/下次不再提醒
- 设置分页：显示/音效/判定，同押连线开关与颜色、车道提示、note 尺寸等

#### 原版对齐（采样实测）

- note 颜色=谱面侧归属（红侧粉/蓝侧蓝），判定线颜色跟随谱面侧
- 判定点环程序化白描边+方向三角+霓虹条，环数随难度键（BASIC/MEDIUM 2 环，HARD/WHITE HARD 3 环）
- 车道提示光柱原版样式：宽绿色竖柱+指向环的箭头，提前一拍淡入、延后一拍淡出
- 同时押连线为项目扩展（原版没有）：默认金色可关可换色

#### 素材管线

- 统一导出器 `export_assets.py`：curated 196+350 件语义纹理，`--full` 全量 130 archive 7671 张参考转储
- 两级皮肤契约与几何对齐写入 docs/assets.md（素材体系单一真相源）

## [v0.1] - 2026-11-28

架构重构批次合并前的基线：网页端谱面预览器（wasm+wgpu）街机对拍验证通过。
