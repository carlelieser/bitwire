//! An unresolved frame's module is named by its file name only when it is
//! Bitwire's own or the system's; any other is [`OTHER`], since its name
//! would tell what the person has installed.

use std::path::Path;

const MAX_LEN: usize = 64;

pub(crate) const OTHER: &str = "other";

#[derive(Clone, Debug, Default)]
pub(crate) struct Places {
    own: Option<String>,
    system: Option<String>,
    /// Module base to path, read when the hook is installed. A module
    /// loaded after then is absent, so a frame in it has no name.
    modules: Vec<(usize, String)>,
}

impl Places {
    pub(crate) fn of_this_process() -> Self {
        let exe = std::env::current_exe().ok();
        let own = exe.as_deref().and_then(Path::parent).and_then(Path::to_str);
        let mut places = Self {
            own: own.map(str::to_owned),
            system: system_folder(),
            modules: Vec::new(),
        };
        places.modules = load_modules(&places);
        places
    }

    #[cfg(test)]
    pub(crate) fn at(own: &str, system: &str) -> Self {
        Self {
            own: Some(own.to_owned()),
            system: Some(system.to_owned()),
            modules: Vec::new(),
        }
    }

    pub(crate) fn path_for_base(&self, base: usize) -> Option<&str> {
        self.modules
            .iter()
            .find(|(known, _)| *known == base)
            .map(|(_, path)| path.as_str())
    }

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

/// Windows paths compare in either case and may be in long-path form.
fn is_same_folder(place: &str, folder: &str) -> bool {
    let bare = |path: &'_ str| {
        let path = path.strip_prefix(r"\\?\").unwrap_or(path);
        path.trim_end_matches(['\\', '/']).to_owned()
    };
    let place = bare(place);
    !place.is_empty() && place.eq_ignore_ascii_case(&bare(folder))
}

/// The loaded modules' bases and paths, read once at install time so a
/// panic never asks the loader (Microsoft, "Dynamic-Link Library Best
/// Practices").
#[cfg(not(windows))]
fn load_modules(_places: &Places) -> Vec<(usize, String)> {
    Vec::new()
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "Toolhelp32 has no safe wrapper")]
fn load_modules(_places: &Places) -> Vec<(usize, String)> {
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, TH32CS_SNAPMODULE,
        TH32CS_SNAPMODULE32,
    };
    let pid = std::process::id();
    // SAFETY: the call takes no pointers from us, and returns a handle
    // owned by us until the `CloseHandle` below.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid) };
    if snapshot.is_null() {
        return Vec::new();
    }
    let mut entry = MODULEENTRY32W {
        dwSize: u32::try_from(std::mem::size_of::<MODULEENTRY32W>()).unwrap_or(0),
        ..unsafe { std::mem::zeroed() }
    };
    let mut modules = Vec::new();
    // SAFETY: `snapshot` is the handle above and is closed only after
    // this loop; `entry` is a live, writable struct whose size we set.
    let mut next = unsafe { Module32FirstW(snapshot, &mut entry as *mut MODULEENTRY32W) };
    while next != 0 {
        if entry.th32ProcessID == pid {
            let length = entry
                .szExePath
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(entry.szExePath.len());
            if let Ok(path) = String::from_utf16(&entry.szExePath[..length])
                && !path.is_empty()
            {
                modules.push((entry.modBaseAddr as usize, path));
            }
        }
        // SAFETY: as above.
        next = unsafe { Module32NextW(snapshot, &mut entry as *mut MODULEENTRY32W) };
    }
    // SAFETY: `snapshot` is the handle above, closed exactly once here.
    unsafe { windows_sys::Win32::Foundation::CloseHandle(snapshot as HANDLE) };
    modules
}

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
    fn a_module_loaded_after_install_is_not_in_the_table() {
        assert_eq!(Places::default().path_for_base(0x1000), None);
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
