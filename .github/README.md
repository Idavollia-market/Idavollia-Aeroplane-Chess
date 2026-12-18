# 飞行棋

2 至 4 人各执一色，率先让四架飞机全部归航的一方获胜。掷出 5 或 6 可以起飞，落到同色格可以跳格，沿虚线飞越还能抄近路。选机时可预览航线和落点。

## 安装

在 Idavollia 游戏市场搜索「飞行棋」，或从 [Releases](https://github.com/Idavollia-market/Idavollia-Aeroplane-Chess/releases/latest) 下载单个 `.atp` 文件，在客户端的「设置 → 游戏插件」中导入。

插件 ID 为 aeroplane_chess，适用于引擎 API 2.x。支持本地单人、联机和全 AI 模拟。

## 开发

使用 Rust 1.100.1 或更高版本，安装 wasm32-unknown-unknown 编译目标。仓库包含插件所需的 SDK。

```powershell
cargo test --locked
cargo build --locked --release --target wasm32-unknown-unknown
Copy-Item target/wasm32-unknown-unknown/release/aeroplane_chess.wasm plugin.wasm
atp validate .
atp pack . -o dist
```

## 素材与许可

棋盘改编自 Mliu92 的 [Fei xing qi board (BYGR)](https://commons.wikimedia.org/wiki/File:Fei_xing_qi_board_(BYGR).svg)，棋盘及封面改编按 [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) 授权。代码和其他素材的许可说明见 [assets/NOTICE.txt](../assets/NOTICE.txt)。
