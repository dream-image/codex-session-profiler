---
quick_id: 260715-nfy
status: planned
description: 将预览图加入 README
files_modified:
  - README.md
  - assets/preview.png
---

# 将预览图加入 README

## Task 1: 添加项目预览图

- files: `README.md`, `assets/preview.png`
- action: 将 `/Users/xieyi07/Desktop/预览图.png` 原样复制为 `assets/preview.png`，在 README 项目简介后新增“预览”章节并使用相对路径展示图片。
- verify: `test -s assets/preview.png && cmp /Users/xieyi07/Desktop/预览图.png assets/preview.png && rg -Fq '![Codex Session Profiler 界面预览](assets/preview.png)' README.md && git diff --check`
- done: GitHub README 能直接显示用户提供的项目截图。
