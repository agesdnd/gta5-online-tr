use std::fs;
use std::path::{Path, PathBuf};
use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellExecuteW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOW;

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

/// Launches GTA 5 cleanly via standard Windows shell execution (zero injection/hooking).
pub fn launch_gta_game(game_dir: &Path) -> Result<(), String> {
    let lower = game_dir.to_string_lossy().to_lowercase();
    let target: String = if lower.contains("epic games") && lower.contains("enhanced") {
        // Epic Games GTA V Enhanced direct launcher exe or executable
        let play = game_dir.join("PlayGTAV.exe");
        let enh = game_dir.join("GTA5_Enhanced.exe");
        if play.exists() {
            play.to_string_lossy().to_string()
        } else if enh.exists() {
            enh.to_string_lossy().to_string()
        } else {
            return Err(format!(
                "GTA 5 başlatıcı dosyası bulunamadı: {}",
                game_dir.display()
            ));
        }
    } else if lower.contains("steam") {
        "steam://rungameid/3240220".to_string()
    } else {
        for cand in ["PlayGTAV.exe", "GTA5_Enhanced.exe", "GTA5.exe"] {
            let p = game_dir.join(cand);
            if p.exists() {
                let op = HSTRING::from("open");
                let tp = HSTRING::from(p.to_string_lossy().as_ref());
                let wd = HSTRING::from(game_dir.to_string_lossy().as_ref());
                unsafe {
                    let _ = ShellExecuteW(
                        HWND::default(),
                        PCWSTR(op.as_ptr()),
                        PCWSTR(tp.as_ptr()),
                        PCWSTR::null(),
                        PCWSTR(wd.as_ptr()),
                        SW_SHOW,
                    );
                }
                return Ok(());
            }
        }
        return Err(format!(
            "GTA 5 çalıştırılabilir dosyası bulunamadı: {}",
            game_dir.display()
        ));
    };

    let op = HSTRING::from("open");
    let tp = HSTRING::from(target);
    let wd = HSTRING::from(game_dir.to_string_lossy().as_ref());
    unsafe {
        let _ = ShellExecuteW(
            HWND::default(),
            PCWSTR(op.as_ptr()),
            PCWSTR(tp.as_ptr()),
            PCWSTR::null(),
            PCWSTR(wd.as_ptr()),
            SW_SHOW,
        );
    }
    Ok(())
}

fn resolve_desktop_dir() -> Option<PathBuf> {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let base = PathBuf::from(&profile);
        let onedrive = base.join("OneDrive").join("Desktop");
        if onedrive.is_dir() {
            return Some(onedrive);
        }
        let standard = base.join("Desktop");
        if standard.is_dir() {
            return Some(standard);
        }
    }
    None
}

fn write_windows_shortcut(
    lnk_path: &Path,
    target_exe: &Path,
    args: &str,
    description: &str,
) -> Result<(), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("IShellLinkW oluşturulamadı: {e}"))?;
        let w_exe = HSTRING::from(target_exe.to_string_lossy().as_ref());
        let w_args = HSTRING::from(args);
        let w_desc = HSTRING::from(description);
        let work_dir = target_exe
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_string_lossy()
            .to_string();
        let w_wd = HSTRING::from(work_dir);

        link.SetPath(PCWSTR(w_exe.as_ptr()))
            .map_err(|e| e.to_string())?;
        link.SetArguments(PCWSTR(w_args.as_ptr()))
            .map_err(|e| e.to_string())?;
        link.SetDescription(PCWSTR(w_desc.as_ptr()))
            .map_err(|e| e.to_string())?;
        link.SetWorkingDirectory(PCWSTR(w_wd.as_ptr()))
            .map_err(|e| e.to_string())?;
        link.SetIconLocation(PCWSTR(w_exe.as_ptr()), 0)
            .map_err(|e| e.to_string())?;

        let pf: IPersistFile = link.cast().map_err(|e| e.to_string())?;
        let w_lnk = HSTRING::from(lnk_path.to_string_lossy().as_ref());
        pf.Save(PCWSTR(w_lnk.as_ptr()), true)
            .map_err(|e| format!("Kısayol kaydedilemedi: {e}"))?;
    }
    Ok(())
}

/// Creates two desktop `.lnk` shortcuts: Clean Online (+ Translator) and Modded Story Mode.
pub fn create_desktop_shortcuts(exe_path: &Path) -> Result<(PathBuf, PathBuf), String> {
    let desktop =
        resolve_desktop_dir().ok_or_else(|| "Masaüstü klasörü bulunamadı.".to_string())?;
    let online_lnk = desktop.join("GTA 5 Online (Temiz + Ceviri).lnk");
    let story_lnk = desktop.join("GTA 5 Hikaye (Modlu).lnk");
    write_windows_shortcut(
        &online_lnk,
        exe_path,
        "--launch-online",
        "Modlari yedekler, Temiz GTA Online'i ve canli ceviriyi baslatir",
    )?;
    write_windows_shortcut(
        &story_lnk,
        exe_path,
        "--launch-story",
        "Modlari geri yukler ve Modlu GTA 5 Hikaye Modunu baslatir",
    )?;
    Ok((online_lnk, story_lnk))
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
