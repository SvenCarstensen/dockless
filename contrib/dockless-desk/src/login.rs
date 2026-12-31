use std::fs::{self, File, Permissions};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

// Opt-in login item: manages one launch agent plist, matched byte for byte.
static PLIST: &[u8] = include_bytes!("../assets/de.dockless.desk.login.plist");
const APP_BIN: &str = "/Applications/Dockless Desk.app/Contents/MacOS/dockless-desk";

fn plist_path() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Library/LaunchAgents/de.dockless.desk.login.plist"))
        .ok_or_else(|| crate::i18n::tr("Die HOME-Umgebungsvariable ist nicht gesetzt.").into())
}

pub fn enabled() -> bool {
    plist_path()
        .ok()
        .and_then(|p| fs::read(p).ok())
        .is_some_and(|c| c == PLIST)
}

pub fn set(desired: bool) -> Result<(), String> {
    let path = plist_path()?;
    if desired {
        enable(&path)
    } else {
        disable(&path)
    }
}

fn e(err: std::io::Error) -> String {
    crate::localized!("Dateisystemfehler: {err}", err)
}

fn enable(p: &Path) -> Result<(), String> {
    if !Path::new(APP_BIN).exists() {
        return Err(crate::i18n::tr("Die App wurde nicht unter /Applications gefunden.").into());
    }
    match fs::symlink_metadata(p) {
        Ok(md) if md.is_symlink() => {
            Err(crate::i18n::tr("Es existiert bereits ein symbolischer Link an diesem Ort.").into())
        }
        Ok(_) if fs::read(p).map_err(e)? == PLIST => Ok(()),
        Ok(_) => Err(crate::i18n::tr(
            "Es existiert bereits eine nicht verwaltete Datei an diesem Ort.",
        )
        .into()),
        Err(_) => {
            fs::create_dir_all(p.parent().expect("plist path has a parent")).map_err(e)?;
            let mut f = File::create_new(p).map_err(e)?;
            f.write_all(PLIST).map_err(e)?;
            f.set_permissions(Permissions::from_mode(0o600)).map_err(e)
        }
    }
}

// Disabling takes effect at next login; the running app is not touched.
fn disable(p: &Path) -> Result<(), String> {
    match fs::symlink_metadata(p) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(e(err)),
        Ok(md) if md.is_symlink() => Err(crate::i18n::tr(
            "Die Autostart-Datei ist ein symbolischer Link und wird nicht entfernt.",
        )
        .into()),
        Ok(_) if fs::read(p).map_err(e)? == PLIST => fs::remove_file(p).map_err(e),
        Ok(_) => {
            Err(crate::i18n::tr("Die Datei wurde verändert und wird daher nicht entfernt.").into())
        }
    }
}
