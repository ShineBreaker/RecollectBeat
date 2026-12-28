# 皮肤精灵来源说明

`assets/skin/sprites/*.svg` 与 `viewer/www/ui/*.svg`、`crates/rbrender/assets/{lettering,ready}.{svg,png}`
均为本项目遵循 `DESIGN.md`（MD3E × Reflesia 表现主义秘仪圣匣）准则原创绘制的程序化矢量与
参数化粒子精灵：

- `scripts/art/tokens.py`：全局颜色、形状、材质与排版 Token；
- `scripts/art/gen_skin_sprites.py`：确定性生成全部 98 张游玩区精灵 SVG（含 VO 与 Slider 原创矢量系列）；
- `assets/skin/pack.py`：打包生成 `atlas.png` / `atlas.json` / `preview.png`，并同步导出
  `viewer/www/ui/atlas.svg` 与 `viewer/www/ui/atlas.json`；
- `scripts/art/gen_lettering.py`：生成并栅格化内置判定字、演出标题与量表图；
- `scripts/art/gen_ui_skin.py`：生成全套 210 张界面皮肤 SVG（配合 `player/scripts/rasterize-ui.py`
  与 `player/scripts/difficulty-light.py` 产出 Android 端贴图与 `assets/ui-select/MANIFEST.json`）。

仓库内不包含任何第三方游戏的原始贴图字节。
