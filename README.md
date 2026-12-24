# ClearZip

简洁、轻量的 Rust 桌面压缩与解压工具。

## v0.1.2 · Sky Studio

暖色纸张、森林绿控件与手绘 SVG 图形，城堡飞行进度直接反映实际归档进度。

## 功能

- 支持 ZIP、TAR.GZ 压缩及 ZIP、TAR.GZ、TGZ 解压
- 支持中英文界面切换（使用本机中文字体）
- 拖放文件或文件夹，亦可使用系统文件选择器
- 快速、均衡、最大三种压缩等级
- 后台处理并显示进度，保留空文件夹
- 解压时校验路径并拒绝符号链接和特殊文件，避免覆盖已有文件

## 使用方法

打开 ClearZip，选择 Compress（压缩）或 Extract（解压），添加文件，选择输出位置，再点击 Create archive 或 Extract archive。解压会创建一个新目录，如有同名目录会自动追加编号。压缩也要求输出文件尚不存在。

## 从源码运行

安装 Rust stable 工具链后执行：

```sh
cargo run --release
```

在 Linux 上需要系统图形环境及 egui/rfd 所需依赖。Windows 和 macOS 使用原生窗口与文件选择器。

```sh
cargo test
cargo build --release
```

## License

[MIT](LICENSE)
