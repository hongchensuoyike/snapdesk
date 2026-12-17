//! 开发诊断工具：检查辅助功能权限，并可选地把指定进程名的窗口吸附到测试矩形。
//!
//!   cargo run --bin native_probe -- overlay-preview          # 只列出该进程的窗口
//!   cargo run --bin native_probe -- overlay-preview --snap   # 把第一个窗口吸附到测试矩形并读回结果
//!
//! 先单独启动 `cargo run --bin overlay-preview` 再运行本工具；测试不会碰其它 App 的窗口。

use snapdesk::i18n::Lang;
use snapdesk::native;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let owner = args.first().cloned().unwrap_or_else(|| "overlay-preview".into());
    let do_snap = args.iter().any(|a| a == "--snap");
    println!("trusted = {}", native::is_trusted());
    println!("pointer = {:?}", native::pointer_top_left());
    println!("mouse_down = {}", native::left_mouse_down());
    let windows = native::window_bounds_of_owner(&owner);
    println!("windows of {owner}: {windows:?}");
    if !do_snap { return; }
    let Some(b) = windows.first().copied() else {
        eprintln!("没找到 {owner} 的窗口；先启动它再运行 --snap");
        std::process::exit(1);
    };
    // 取标题栏中点作为“拖动结束时的指针位置”。
    let point = (b[0] + b[2] * 0.5, b[1] + 18.0);
    let target = [40.0, 80.0, 720.0, 520.0];
    println!("snap point {point:?} -> target {target:?}");
    match native::snap_under_pointer(point, target, Lang::ZhHans) {
        Ok(ok) => println!("ok: app={} actual={:?}", ok.app, ok.actual),
        Err(err) => println!("error: {err}"),
    }
    std::thread::sleep(std::time::Duration::from_millis(500));
    println!("after (500ms): {:?}", native::window_bounds_of_owner(&owner));
}
