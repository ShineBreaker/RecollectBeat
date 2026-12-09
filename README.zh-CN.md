# RecollectBeat

**[English](README.md) · [简体中文](README.zh-CN.md)**

面向自制谱社区的开源节奏游戏玩法模拟器——在手机和浏览器里复活的 REFLEC BEAT
悠久のリフレシア。对标 AstroDX 之于 maimai：自带皮肤与选曲层，导入自己的谱面，随时随地开打。

## 它能做什么

- **街机级手感还原**——判定、计分、物件运动与对战 CPU 按原版引擎的实测行为重写，
  逐帧与街机采样比对验证。
- **你的谱面，随身带走**——谱面采用自制谱社区 JSON 格式，手机上直接导入歌曲目录或压缩包，
  导入即玩。
- **Android 原生触摸体验**——纳秒级触摸时间戳直通判定引擎，另有上下半屏双人模式。
- **网页端谱面预览器**——把谱面拖进浏览器即可检视物件运动与渲染：AutoPlay、播放条、
  A–B 循环、变速。在线实例：**<https://recollectbeat.pages.dev>**
- **皮肤可换**——原版视觉布局用自绘素材重建；导入皮肤压缩包即刻换肤，无需重启。
- **手感微调**——HI-SPEED 按原版 0.1 步进，判定字幕大小与位置滑杆，打击音家族与判定音、
  每设备音频偏移校准。

## 获取

- **Android**：到 [GitHub releases](https://github.com/ShineBreaker/RecollectBeat/releases)
  下载 APK（Android 10+，API 29）。进 设置 → 导入 导入曲包。
- **网页**：打开 <https://recollectbeat.pages.dev>，免安装免注册。

游戏本体**不包含任何原版版权素材**：没有原版贴图、曲绘、音频或字体。谱面、皮肤与音效包
由玩家自行导入；缺失的部分全部用内置自绘素材兜底。

## 开发者

Android 客户端与浏览器预览器共用同一份 Rust 核心（`rbsim` 模拟核心 + `rbrender` wgpu
管线），两端行为逐位一致。构建说明、谱面格式、素材契约与街机对齐证据都在文档里：

| 文档 | 内容 |
|---|---|
| [AGENTS.md](AGENTS.md) | 仓库结构、构建与测试命令、贡献约定 |
| [docs/tech-profile.md](docs/tech-profile.md) | 原版技术画像：程序结构、格式、游玩规则 |
| [docs/chart-format.md](docs/chart-format.md) | 社区 JSON 谱面规范 |
| [docs/assets.md](docs/assets.md) | 素材清单、规格与缺失降级契约 |
| [docs/ui-design.md](docs/ui-design.md) | 客户端界面设计决策 |
| [viewer/README.md](viewer/README.md) | 网页预览器：构建、本地服务、部署 |
| [viewer/docs/verification.md](viewer/docs/verification.md) | 与街机采样逐帧对拍的方法与结论 |

## 许可

代码以 [MIT](LICENSE) 发布。REFLEC BEAT 为科乐美（KONAMI）所有；本项目为非官方同人作品，
与官方无关，且不分发任何科乐美素材。
