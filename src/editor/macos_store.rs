use super::{FileDialog, settings::Settings};
use objc2::rc::Retained;
use objc2_foundation::{
    NSData, NSURL, NSURLBookmarkCreationOptions, NSURLBookmarkResolutionOptions,
};
use std::ffi::{CStr, CString, OsStr};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr;

const BOOKMARKS: &str = "macAppStoreProjectFolders";

#[derive(Default)]
pub(super) struct Directories {
    selected: Vec<PathBuf>,
    restored: Vec<ScopedUrl>,
}

struct ScopedUrl(Retained<NSURL>);

impl Drop for ScopedUrl {
    fn drop(&mut self) {
        // The wrapper is created only after a successful call to startAccessing.
        unsafe { self.0.stopAccessingSecurityScopedResource() };
    }
}

fn url_path(url: &NSURL) -> PathBuf {
    // NSURL owns the filesystem representation until the URL is released.
    let bytes = unsafe { CStr::from_ptr(url.fileSystemRepresentation().as_ptr()) }.to_bytes();
    PathBuf::from(OsStr::from_bytes(bytes))
}

fn contains(directory: &Path, path: &Path) -> bool {
    path.starts_with(directory)
        || directory
            .canonicalize()
            .ok()
            .zip(path.canonicalize().ok())
            .is_some_and(|(directory, path)| path.starts_with(directory))
}

impl Directories {
    pub(super) fn authorize(&mut self, path: &Path, settings: &mut Settings) -> bool {
        let absolute_path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
        let Some(directory) = absolute_path.parent() else {
            return false;
        };
        if self
            .selected
            .iter()
            .any(|selected| contains(selected, directory))
        {
            return true;
        }
        if let Some(bookmarks) = settings.value[BOOKMARKS].as_object() {
            for (folder, bookmark) in bookmarks {
                if !contains(Path::new(folder), directory) {
                    continue;
                }
                let Ok(bytes) = serde_json::from_value::<Vec<u8>>(bookmark.clone()) else {
                    continue;
                };
                // A null stale pointer is supported. A moved or expired bookmark is reauthorized.
                let url = unsafe {
                    NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
                        &NSData::with_bytes(&bytes),
                        NSURLBookmarkResolutionOptions::WithSecurityScope,
                        None,
                        ptr::null_mut(),
                    )
                };
                if let Ok(url) = url
                    && contains(&url_path(&url), directory)
                    && unsafe { url.startAccessingSecurityScopedResource() }
                {
                    self.selected.push(url_path(&url));
                    self.restored.push(ScopedUrl(url));
                    return true;
                }
            }
        }

        let Some(selected) = FileDialog::new()
            .set_title("Allow access to the folder containing the project and its assets")
            .set_directory(directory)
            .pick_folder()
            .filter(|selected| contains(selected, directory))
        else {
            return false;
        };
        self.selected.push(selected.clone());
        if let Ok(path) = CString::new(selected.as_os_str().as_bytes()) {
            // OpenPanel has already granted access to this user-selected directory.
            let url = unsafe {
                NSURL::fileURLWithFileSystemRepresentation_isDirectory_relativeToURL(
                    ptr::NonNull::from(&path.as_bytes_with_nul()[0]).cast(),
                    true,
                    None,
                )
            };
            if let Ok(bookmark) = url
                .bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
                    NSURLBookmarkCreationOptions::WithSecurityScope,
                    None,
                    None,
                )
            {
                settings.value[BOOKMARKS][selected.to_string_lossy().as_ref()] =
                    serde_json::json!(bookmark.to_vec());
                let _ = settings.save();
            }
        }
        true
    }
}
