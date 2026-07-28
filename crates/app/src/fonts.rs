//! 安装系统中文字体，解决 egui 默认字体缺汉字的问题。

use egui::{FontData, FontDefinitions, FontFamily};

/// 按优先级尝试加载 Windows 常见中文字体（优先 .ttf，.ttc 部分环境可能失败）。
pub fn install_cjk_fonts(ctx: &egui::Context) {
    let candidates = [
        r"C:\Windows\Fonts\simhei.ttf",   // 黑体
        r"C:\Windows\Fonts\simkai.ttf",   // 楷体
        r"C:\Windows\Fonts\simfang.ttf",  // 仿宋
        r"C:\Windows\Fonts\Deng.ttf",     // 等线
        r"C:\Windows\Fonts\msyh.ttf",     // 微软雅黑（若存在独立 ttf）
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\simsun.ttc",
    ];

    let mut fonts = FontDefinitions::default();
    let mut loaded_name: Option<String> = None;

    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let name = format!("cjk_{}", path.rsplit('\\').next().unwrap_or("font"));
            // TTC 偶发解析失败，用 try 语义：插入后若后续 set_fonts panic 会难恢复，
            // 这里先校验能否被 egui 接受——ab_glyph 对部分 TTC 会在首次绘制时报错。
            // 仅对明确 .ttf 直接使用；.ttc 也尝试，失败则跳过由下一字体兜底。
            if path.ends_with(".ttc") {
                // 跳过 ttc，避免运行时花屏；Windows 通常有 simhei.ttf
                continue;
            }
            fonts.font_data.insert(
                name.clone(),
                FontData::from_owned(bytes).into(),
            );
            loaded_name = Some(name);
            break;
        }
    }

    // 若只有 ttc 可用，再尝试 msyh.ttc / simsun.ttc
    if loaded_name.is_none() {
        for path in [r"C:\Windows\Fonts\msyh.ttc", r"C:\Windows\Fonts\simsun.ttc"] {
            if let Ok(bytes) = std::fs::read(path) {
                let name = "cjk_fallback_ttc".to_string();
                fonts
                    .font_data
                    .insert(name.clone(), FontData::from_owned(bytes).into());
                loaded_name = Some(name);
                break;
            }
        }
    }

    if let Some(name) = loaded_name {
        // 优先用中文字体，缺字形时回退到默认
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, name.clone());
        }
        if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
            family.insert(0, name);
        }
        ctx.set_fonts(fonts);
        tracing::info!("已加载中文字体");
    } else {
        tracing::warn!("未找到可用中文字体，界面汉字可能显示为方框");
    }
}
