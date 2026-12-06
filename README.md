# ImageJ Rust · Windows 中文版

以 Rust 重写 ImageJ 1.x 的 Windows 桌面图像分析程序，采用中文界面和白底蓝色风格。项目仍在开发中，科研测量前请先核对图像标定并保留原始数据。

## 来源

- 原版：[ImageJ 1.x 官方源码](https://imagej.net/ij/source/)；对照基线为 [ImageJ 1.54u9](https://github.com/imagej/ImageJ/tree/a376e43fad41a7337f7f01433c9673ed376b40e6)。
- 部分设计和 Rust 实现参考：[ImageJrs](https://github.com/ryanguo13/ImageJrs)。
- 中文字体使用 Noto Sans CJK 子集，许可见 [`assets/OFL-Noto-CJK.txt`](assets/OFL-Noto-CJK.txt)。

## 已完成

- 多图像窗口、图像栈及 C/Z/T 超栈浏览，通道复合显示、范围复制与 Z 投影。
- 矩形、椭圆、多边形和直线选区，ROI 管理、叠加层、ImageJ ROI/ZIP 交换及部分 TIFF 元数据读写。
- 空间标定、长度和面积测量、比例尺出图、灰度剖面、阈值与颗粒分析，支持 CSV 导出。
- 常用图像处理：滤波、背景扣除、傅里叶变换、二值处理、分水岭、尺寸调整及图像计算。
- TIFF、PNG、JPEG、BMP、GIF、PNM，以及部分 FITS 和 DICOM 文件读取。基础 OME-TIFF 读取已使用合成样本测试，更多实际文件仍需验证。

功能使用方式和具体限制见[功能说明](docs/功能说明.md)。

## 还需完成

- 补齐超栈轴操作、更多选区形状、跨图像边界选区编辑，以及更多图像和测量命令。
- 扩展 OME-TIFF 多系列、多文件和厂商显微图像格式支持，完善元数据保留和真实样本验证。
- 对照 ImageJ 原版继续检查算法差异，并完成更多 Windows 界面、任务栏避让及兼容性测试。
- 插件和宏语言不在当前范围内。

## 构建

需要 Windows、Rust 1.88 或更新版本及相应的链接工具链；运行程序不需要 Java。

```powershell
cargo build --release --locked

# 运行完整测试前获取 ImageJ 原版测试素材
git clone https://github.com/imagej/ImageJ.git upstream
git -C upstream checkout a376e43fad41a7337f7f01433c9673ed376b40e6
cargo test --release --locked
```

程序位于 `target/release/imagej-rust.exe`。部分数值对照测试还需要预先生成 Java 参考数据并设置 `IMAGEJ_REFERENCE_DIR`；未设置时这些对照测试会跳过。源码仓库不包含 `upstream/` 和已构建的 `dist/`，详见[功能说明](docs/功能说明.md)。

原版 ImageJ 的授权声明见其[官方仓库](https://github.com/imagej/ImageJ/blob/master/LICENSE.txt)；本项目的独立代码许可尚未指定。
