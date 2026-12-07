use std::path::PathBuf;

fn is_valid_font_bytes(bytes: &[u8]) -> bool {
    if bytes.len() <= 12 {
        return false;
    }
    matches!(
        &bytes[..4],
        [0x00, 0x01, 0x00, 0x00] | b"OTTO" | b"true" | b"typ1" | b"ttcf"
    )
}

pub fn load_cjk_font_bytes() -> Option<Vec<u8>> {
    if let Ok(env_path) = std::env::var("PD_WORLD_FONT")
        && let Ok(bytes) = std::fs::read(&env_path)
        && is_valid_font_bytes(&bytes)
    {
        return Some(bytes);
    }

    #[cfg(target_os = "windows")]
    let candidates: Vec<PathBuf> = [
        r"C:\Windows\Fonts\Deng.ttf",
        r"C:\Windows\Fonts\simhei.ttf",
        r"C:\Windows\Fonts\msyh.ttc",
    ]
    .into_iter()
    .map(PathBuf::from)
    .collect();

    #[cfg(target_os = "macos")]
    let candidates: Vec<PathBuf> = {
        let mut list = Vec::new();
        if let Some(home) = std::env::var_os("HOME") {
            list.push(PathBuf::from(home).join("Library/Fonts/PingFang.ttc"));
        }
        list.extend(
            [
                "/Library/Fonts/PingFang.ttc",
                "/System/Library/Fonts/PingFang.ttc",
                "/System/Library/Fonts/Hiragino Sans GB.ttc",
                "/System/Library/Fonts/STHeiti Medium.ttc",
                "/System/Library/Fonts/STHeiti Light.ttc",
                "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
                "/System/Library/Fonts/Supplemental/Songti.ttc",
            ]
            .into_iter()
            .map(PathBuf::from),
        );
        list
    };

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let candidates: Vec<PathBuf> = [
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
        "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
    ]
    .into_iter()
    .map(PathBuf::from)
    .collect();

    for path in candidates {
        if let Ok(bytes) = std::fs::read(path)
            && is_valid_font_bytes(&bytes)
        {
            return Some(bytes);
        }
    }
    None
}

pub fn can_quit_app() -> bool {
    true
}
