//! The module a frame is in, for a frame whose symbol is not read: its
//! file name alone, such as `bitwired.exe` or `ntdll.dll`, when it is one of
//! Bitwire's own binaries or the system's, never the folder it was loaded
//! from; [`OTHER`] for any other module, whose name would tell what the
//! person has installed (A-125).

use std::path::Path;

/// The longest module name a report holds.
const MAX_LEN: usize = 64;

/// What a report holds for a module that is neither Bitwire's nor the
/// system's, such as a shell extension or an antivirus's hook.
pub(crate) const OTHER: &str = "other";

/// The folders whose modules a report names, read when the hook is
/// installed: the one Bitwire's binary runs from and the system's.
#[derive(Clone, Debug, Default)]
pub(crate) struct Places {
    own: Option<String>,
    system: Option<String>,
}

impl Places {
    pub(crate) fn of_this_process() -> Self {
        let exe = std::env::current_exe().ok();
        let own = exe.as_deref().and_then(Path::parent).and_then(Path::to_str);
        Self {
            own: own.map(str::to_owned),
            system: system_folder(),
        }
    }

    #[cfg(test)]
    pub(crate) fn at(own: &str, system: &str) -> Self {
        Self {
            own: Some(own.to_owned()),
            system: Some(system.to_owned()),
        }
    }

    /// The name a module loaded from `path` is written with: its file
    /// name, when the module is in one of these folders and the name is
    /// plain ASCII letters, digits, dots, dashes and underscores, at most
    /// [`MAX_LEN`] of them; [`OTHER`] when it is in no such folder; none
    /// for a name of theirs that is not plain.
    pub(crate) fn name(&self, path: &str) -> Option<String> {
        let (folder, name) = path.rsplit_once(['\\', '/']).unwrap_or(("", path));
        let mut known = [&self.own, &self.system].into_iter().flatten();
        if !known.any(|place| is_same_folder(place, folder)) {
            return Some(OTHER.to_owned());
        }
        let is_allowed = |character: char| character.is_ascii_alphanumeric() || "._-".contains(character);
        let is_plain = !name.is_empty() && name.len() <= MAX_LEN && name.chars().all(is_allowed);
        is_plain.then(|| name.to_owned())
    }
}

/// Whether two of the system's paths are one folder: Windows's names are
/// the same in either case, and may be written in its long-path form.
fn is_same_folder(place: &str, folder: &str) -> bool {
    let bare = |path: &'_ str| {
        let path = path.strip_prefix(r"\\?\").unwrap_or(path);
        path.trim_end_matches(['\\', '/']).to_owned()
    };
    let place = bare(place);
    !place.is_empty() && place.eq_ignore_ascii_case(&bare(folder))
}

/// The path the system loaded the module at `base` from. Never called
/// while backtrace's lock is held: the call can wait for the loader's lock,
/// which must not be asked for under another (Microsoft, "Dynamic-Link
/// Library Best Practices").
#[cfg(windows)]
pub(crate) fn path_of(base: usize) -> Option<String> {
    let mut path = [0_u16; 1024];
    let length = usize::try_from(module_file_name(base, &mut path)).ok()?;
    // Nothing read, or a path cut short to the buffer, whose last name
    // would not be the module's.
    if length == 0 || length >= path.len() {
        return None;
    }
    String::from_utf16(&path[..length]).ok()
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "GetModuleFileNameW has no safe wrapper")]
fn module_file_name(base: usize, path: &mut [u16; 1024]) -> u32 {
    let size = u32::try_from(path.len()).unwrap_or(u32::MAX);
    let module = std::ptr::without_provenance_mut(base);
    // SAFETY: any `module` is sound: the loader only looks the handle up
    // among the loaded modules, and returns 0 for one that is none (a JIT
    // table's base). The call writes at most `size` units into `path`,
    // which holds that many, and reads nothing else of ours.
    unsafe { windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW(module, path.as_mut_ptr(), size) }
}

/// Only Windows says a frame's module without reading its symbols.
#[cfg(not(windows))]
pub(crate) fn path_of(_base: usize) -> Option<String> {
    None
}

/// The system's folder of its own libraries, such as `C:\Windows\System32`.
#[cfg(windows)]
fn system_folder() -> Option<String> {
    let mut folder = [0_u16; 1024];
    let length = usize::try_from(system_directory(&mut folder)).ok()?;
    // Nothing read, or a buffer too small, when the call returns the size
    // it needs.
    if length == 0 || length >= folder.len() {
        return None;
    }
    String::from_utf16(&folder[..length]).ok()
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "GetSystemDirectoryW has no safe wrapper")]
fn system_directory(folder: &mut [u16; 1024]) -> u32 {
    let size = u32::try_from(folder.len()).unwrap_or(u32::MAX);
    // SAFETY: the call writes at most `size` units into `folder`, which
    // holds that many, and reads nothing of ours.
    unsafe { windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(folder.as_mut_ptr(), size) }
}

#[cfg(not(windows))]
fn system_folder() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::{OTHER, Places};

    #[test]
    fn a_module_is_named_only_when_it_is_bitwires_or_the_systems() {
        let places = Places::at(
            r"C:\Users\someone\AppData\Local\Programs\Bitwire",
            r"C:\Windows\system32",
        );
        let long = format!(r"C:\Windows\system32\{}.dll", "a".repeat(61));
        let cases = [
            (
                r"C:\Users\someone\AppData\Local\Programs\Bitwire\bitwired.exe",
                Some("bitwired.exe"),
            ),
            (r"C:\WINDOWS\System32\ntdll.dll", Some("ntdll.dll")),
            (r"\\?\C:\Windows\System32\KERNEL32.DLL", Some("KERNEL32.DLL")),
            (
                r"C:\Users\someone\AppData\Local\Programs\Bitwire\my tool.dll",
                None,
            ),
            (r"C:\Windows\system32\Résumé.dll", None),
            (r"C:\Windows\system32\", None),
            (long.as_str(), None),
            (r"C:\Program Files\Antivirus\hook64.dll", Some(OTHER)),
            (
                r"C:\Users\someone\AppData\Local\Programs\Bitwire\plugins\tool.dll",
                Some(OTHER),
            ),
            (r"C:\Windows\WinSxS\amd64_comctl32\comctl32.dll", Some(OTHER)),
            ("helper.dll", Some(OTHER)),
            ("", Some(OTHER)),
        ];
        for (path, named) in cases {
            assert_eq!(places.name(path).as_deref(), named, "{path}");
        }
    }

    #[test]
    fn with_no_folder_known_every_module_is_other() {
        assert_eq!(
            Places::default()
                .name(r"C:\Windows\system32\ntdll.dll")
                .as_deref(),
            Some(OTHER)
        );
    }
}
