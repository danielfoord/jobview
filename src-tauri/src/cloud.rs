//! Whether iCloud has a file yet. Writing to its folder works without a connection, and when the account is full.

use std::path::Path;

/// Nothing if the file isn't in iCloud. An error is what macOS says about it.
#[cfg(target_os = "macos")]
pub fn uploaded(file: &Path) -> Option<Result<bool, String>> {
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{
        NSError, NSNumber, NSString, NSURL, NSURLIsUbiquitousItemKey, NSURLResourceKey, NSURLUbiquitousItemIsUploadedKey, NSURLUbiquitousItemUploadingErrorKey,
    };

    // A new one each time: it remembers what it was told.
    let url = NSURL::fileURLWithPath(&NSString::from_str(file.to_str()?));
    let value = |key: &NSURLResourceKey| -> Option<Retained<AnyObject>> {
        let mut value = None;
        // SAFETY: the value is checked before it is used as anything.
        unsafe { url.getResourceValue_forKey_error(&mut value, key) }.ok()?;
        value
    };
    let yes = |key: &NSURLResourceKey| value(key).and_then(|v| v.downcast::<NSNumber>().ok()).is_some_and(|n| n.as_bool());
    // SAFETY: constants of the system.
    let (cloud, done, error) = unsafe { (NSURLIsUbiquitousItemKey, NSURLUbiquitousItemIsUploadedKey, NSURLUbiquitousItemUploadingErrorKey) };
    if !yes(cloud) {
        return None;
    }
    if yes(done) {
        return Some(Ok(true));
    }
    Some(value(error).and_then(|v| v.downcast::<NSError>().ok()).map_or(Ok(false), |e| Err(e.localizedDescription().to_string())))
}

#[cfg(not(target_os = "macos"))]
pub fn uploaded(_: &Path) -> Option<Result<bool, String>> {
    None
}
