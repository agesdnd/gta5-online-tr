use std::fs;
use std::path::{Path, PathBuf};

/// Known single-player mod files/folders to move cleanly out of GTA5 before Online.
pub const MOD_FILES: &[&str] = &[
    "dinput8.dll",
    "ScriptHookV.dll",
    "ScriptHookVDotNet.asi",
    "ScriptHookVDotNet.dll",
    "ScriptHookVDotNet2.dll",
    "ScriptHookVDotNet3.dll",
    "ScriptHookVDotNet.ini",
    "ScriptHookVDotNet.log",
    "OpenIV.asi",
    "openCameraV.asi",
    "Menyoo.asi",
    "NativeTrainer.asi",
    "EnhancedNativeTrainer.asi",
    "HeapAdjuster.asi",
    "HeapAdjuster.ini",
    "PackfileLimitAdjuster.asi",
    "PackfileLimitAdjuster.ini",
    "NoBoundaryLimits.asi",
    "Gameconfig.xml",
    "args.txt",
    "commandline.txt",
    "asiloader.log",
    "ScriptHookV.log",
    "dxgi.dll",
    "d3d11.dll",
    "ReShade.ini",
];

pub const MOD_DIRS: &[&str] = &[
    "mods",
    "scripts",
    "menyooStuff",
    "Plugins",
    "reshade-shaders",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameModeStatus {
    CleanOnline { backed_up_count: usize },
    ModdedStory { active_mod_items: Vec<String> },
    GameDirMissing,
}

pub fn inspect_status(game_dir: &Path, backup_dir: &Path) -> GameModeStatus {
    if !game_dir.exists() {
        return GameModeStatus::GameDirMissing;
    }
    let active = find_active_mod_items(game_dir);
    if !active.is_empty() {
        return GameModeStatus::ModdedStory {
            active_mod_items: active,
        };
    }
    let backed_up = if backup_dir.exists() {
        fs::read_dir(backup_dir)
            .map(|rd| rd.filter_map(|e| e.ok()).count())
            .unwrap_or(0)
    } else {
        0
    };
    GameModeStatus::CleanOnline {
        backed_up_count: backed_up,
    }
}

/// Scans the game folder for any mod files, `.asi` plugins, or mod folders (Online safety lock).
pub fn find_active_mod_items(game_dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let Ok(entries) = fs::read_dir(game_dir) else {
        return found;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let lower = name.to_lowercase();
        let is_known_file = MOD_FILES.iter().any(|m| m.eq_ignore_ascii_case(&name));
        let is_known_dir = MOD_DIRS.iter().any(|m| m.eq_ignore_ascii_case(&name));
        let is_asi = lower.ends_with(".asi");
        if is_known_file || is_known_dir || is_asi {
            found.push(name);
        }
    }
    found.sort();
    found
}

fn move_entry(src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    // Cross-volume fallback: copy then remove
    if src.is_dir() {
        copy_dir_all(src, dst)?;
        fs::remove_dir_all(src)
            .map_err(|e| format!("Klasör silinemedi ({}): {e}", src.display()))?;
    } else {
        fs::copy(src, dst).map_err(|e| format!("Dosya kopyalanamadı ({}): {e}", src.display()))?;
        fs::remove_file(src).map_err(|e| format!("Dosya silinemedi ({}): {e}", src.display()))?;
    }
    Ok(())
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let ty = entry.file_type().map_err(|e| e.to_string())?;
        let target = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Switches to 100% clean GTA Online mode with transactional rollback on error.
pub fn switch_to_online(
    game_dir: &Path,
    backup_dir: &Path,
    gta_running: bool,
) -> Result<usize, String> {
    if gta_running {
        return Err("GTA 5 şu an açık! Mod geçişi yapmadan önce oyunu kapatın.".into());
    }
    if !game_dir.exists() {
        return Err(format!("GTA 5 klasörü bulunamadı: {}", game_dir.display()));
    }
    fs::create_dir_all(backup_dir).map_err(|e| e.to_string())?;

    let active = find_active_mod_items(game_dir);
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for name in &active {
        let src = game_dir.join(name);
        let dst = backup_dir.join(name);
        if dst.exists() {
            if dst.is_dir() {
                let _ = fs::remove_dir_all(&dst);
            } else {
                let _ = fs::remove_file(&dst);
            }
        }
        if let Err(err) = move_entry(&src, &dst) {
            // Rollback moved items on failure
            for (orig, backed) in moved.into_iter().rev() {
                let _ = move_entry(&backed, &orig);
            }
            return Err(format!("Online geçiş başarısız (geri alındı): {err}"));
        }
        moved.push((src, dst));
    }

    // Safety lock verification
    let leftovers = find_active_mod_items(game_dir);
    if !leftovers.is_empty() {
        return Err(format!(
            "Online Güvenlik Kilidi: Temizlenemeyen mod öğeleri var: {}",
            leftovers.join(", ")
        ));
    }
    Ok(moved.len())
}

/// Restores backed-up single-player mods for Modded Story Mode with rollback on error.
pub fn switch_to_story(
    game_dir: &Path,
    backup_dir: &Path,
    gta_running: bool,
) -> Result<usize, String> {
    if gta_running {
        return Err("GTA 5 şu an açık! Mod geçişi yapmadan önce oyunu kapatın.".into());
    }
    if !game_dir.exists() {
        return Err(format!("GTA 5 klasörü bulunamadı: {}", game_dir.display()));
    }
    if !backup_dir.exists() {
        return Err("Yedeklenmiş mod klasörü bulunamadı.".into());
    }
    let items: Vec<String> = fs::read_dir(backup_dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    if items.is_empty() {
        return Err("Yedek klasöründe geri yüklenecek mod dosyası yok.".into());
    }

    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for name in &items {
        let src = backup_dir.join(name);
        let dst = game_dir.join(name);
        if dst.exists() {
            if dst.is_dir() {
                let _ = fs::remove_dir_all(&dst);
            } else {
                let _ = fs::remove_file(&dst);
            }
        }
        if let Err(err) = move_entry(&src, &dst) {
            for (orig, restored) in moved.into_iter().rev() {
                let _ = move_entry(&restored, &orig);
            }
            return Err(format!("Hikaye modu geçişi başarısız (geri alındı): {err}"));
        }
        moved.push((src, dst));
    }
    Ok(moved.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn online_and_story_switch_roundtrip() {
        let base = std::env::temp_dir().join(format!("gta5_tr_mod_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let game = base.join("game");
        let backup = base.join("backup");
        fs::create_dir_all(game.join("mods")).unwrap();
        fs::write(game.join("GTA5_Enhanced.exe"), b"vanilla").unwrap();
        fs::write(game.join("dinput8.dll"), b"mod").unwrap();
        fs::write(game.join("ScriptHookV.dll"), b"mod").unwrap();
        fs::write(game.join("CustomPlugin.asi"), b"mod").unwrap();
        fs::write(game.join("mods").join("update.rpf"), b"mod").unwrap();

        assert!(matches!(
            inspect_status(&game, &backup),
            GameModeStatus::ModdedStory { .. }
        ));
        // Blocks when game is running
        assert!(switch_to_online(&game, &backup, true).is_err());

        let moved_out = switch_to_online(&game, &backup, false).unwrap();
        assert_eq!(moved_out, 4);
        assert!(game.join("GTA5_Enhanced.exe").exists());
        assert!(find_active_mod_items(&game).is_empty());
        assert_eq!(
            inspect_status(&game, &backup),
            GameModeStatus::CleanOnline { backed_up_count: 4 }
        );

        let moved_back = switch_to_story(&game, &backup, false).unwrap();
        assert_eq!(moved_back, 4);
        assert!(game.join("dinput8.dll").exists());
        assert!(game.join("mods").join("update.rpf").exists());
        let _ = fs::remove_dir_all(&base);
    }
}
