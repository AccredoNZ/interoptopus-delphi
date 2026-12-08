use crate::Result;
use std::path::Path;

#[cfg(windows)]
pub fn check_space(directory: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let directory: Vec<u16> = directory.as_os_str().encode_wide().chain(Some(0)).collect();
    let (mut available, mut total, mut free) = (0, 0, 0);
    // SAFETY: the directory is NUL-terminated and all output pointers are valid
    // writable u64 values for the duration of this synchronous Windows call.
    if unsafe { GetDiskFreeSpaceExW(directory.as_ptr(), &mut available, &mut total, &mut free) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    enough_space(available, total)
}

#[cfg(not(windows))]
pub fn check_space(_directory: &Path) -> Result<()> {
    Err("Native Delphi proofs require Windows".into())
}

#[cfg(any(windows, test))]
fn enough_space(available: u64, total: u64) -> Result<()> {
    let reserve = (50 << 30).max(total.div_ceil(10));
    let remaining = available.checked_sub(3 << 30).ok_or("Insufficient free space for proof builds")?;
    if remaining < reserve {
        return Err("Insufficient free space for proof builds".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserve_uses_fifty_gib_or_ten_percent_whichever_is_greater() {
        assert!(enough_space(53 << 30, 500 << 30).is_ok());
        assert!(enough_space((53 << 30) - 1, 500 << 30).is_err());
        assert!(enough_space(103 << 30, 1000 << 30).is_ok());
        assert!(enough_space((103 << 30) - 1, 1000 << 30).is_err());
        assert!(enough_space(103 << 30, (1000 << 30) + 1).is_err());
    }

    #[test]
    fn build_estimate_cannot_underflow_available_space() {
        assert!(enough_space(0, 100 << 30).is_err());
        assert!(enough_space((3 << 30) - 1, 100 << 30).is_err());
    }
}
