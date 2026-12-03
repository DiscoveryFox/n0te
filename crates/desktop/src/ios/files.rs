//! Files on the iPad: picking PDFs, `.n0te` notebooks and design files in Files (the iOS
//! counterpart of the Android app's file chooser), copies of files opened with n0te, and the
//! share sheet for exports (save to Files, AirDrop, mail …), where the desktop opens a file
//! with its program.
//!
//! What the app reads it reads from a copy in its own scratch folder (`tmp/n0te/opened`):
//! files from Files or other apps are only lent for a moment (security-scoped URLs).

use std::ffi::OsStr;
use std::io;
use std::path::PathBuf;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSObject, NSObjectProtocol, NSString, NSURL};
use objc2_ui_kit::{UIActivityViewController, UIApplication, UIDocumentPickerDelegate, UIDocumentPickerViewController, UIViewController};
use objc2_uniform_type_identifiers::{UTType, UTTypeJSON, UTTypePDF};

use super::{Event, imp};

/// Where copies of picked and opened files go (the app's scratch folder).
fn inbox() -> PathBuf {
    n0te_platform::paths::runtime_dir().join("opened")
}

/// A copy of the file `url` names, in [`inbox`] (None if it can't be read). Files iOS put
/// into the app's `Documents/Inbox` for it are moved instead (they are ours to keep tidy).
pub(crate) fn take_copy(url: &NSURL) -> Option<PathBuf> {
    let path = PathBuf::from(url.path()?.to_string());
    let name = super::safe_name(&path.file_name()?.to_string_lossy());
    let dir = inbox();
    std::fs::create_dir_all(&dir).ok()?;
    let to = super::free_path(&dir, &name);
    // SAFETY: plain calls on a file URL; balanced below.
    let scoped = unsafe { url.startAccessingSecurityScopedResource() };
    let ours = path.components().any(|c| c.as_os_str() == "Inbox") && path.starts_with(n0te_platform::paths::documents().unwrap_or_default());
    let ok = if ours { std::fs::rename(&path, &to).or_else(|_| std::fs::copy(&path, &to).map(drop)).is_ok() } else { std::fs::copy(&path, &to).is_ok() };
    if scoped {
        unsafe { url.stopAccessingSecurityScopedResource() };
    }
    ok.then_some(to)
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "N0tePickerDelegate"]
    struct PickerDelegate;

    unsafe impl NSObjectProtocol for PickerDelegate {}

    unsafe impl UIDocumentPickerDelegate for PickerDelegate {
        #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
        fn picked(&self, _picker: &UIDocumentPickerViewController, urls: &NSArray<NSURL>) {
            for url in urls.iter() {
                if let Some(path) = take_copy(&url) {
                    super::send(Event::File(path));
                }
            }
        }

        #[unsafe(method(documentPickerWasCancelled:))]
        fn cancelled(&self, _picker: &UIDocumentPickerViewController) {}
    }
);

impl PickerDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

/// The view controller to present from: the window's root, or what it presents already.
fn presenter(mtm: MainThreadMarker) -> Option<Retained<UIViewController>> {
    let mut vc = imp::view(mtm)?.window()?.rootViewController()?;
    while let Some(next) = vc.presentedViewController() {
        vc = next;
    }
    Some(vc)
}

/// Runs `f` on the main thread (at once when this is it).
fn on_main(f: impl FnOnce(MainThreadMarker) + Send + 'static) {
    match MainThreadMarker::new() {
        Some(mtm) => f(mtm),
        None => dispatch2::DispatchQueue::main().exec_async(move || {
            if let Some(mtm) = MainThreadMarker::new() {
                f(mtm)
            }
        }),
    }
}

/// Shows the Files picker for PDFs, `.n0te` notebooks and design files (several at once).
pub fn pick() {
    on_main(|mtm| {
        let Some(vc) = presenter(mtm) else { return };
        // SAFETY: UTType's constants are plain objects.
        let mut types: Vec<Retained<UTType>> = unsafe { vec![UTTypePDF.retain(), UTTypeJSON.retain()] };
        types.extend(["n0te", "n0style"].into_iter().filter_map(|e| UTType::typeWithFilenameExtension(&NSString::from_str(e))));
        let picker = UIDocumentPickerViewController::initForOpeningContentTypes_asCopy(UIDocumentPickerViewController::alloc(mtm), &NSArray::from_retained_slice(&types), true);
        picker.setAllowsMultipleSelection(true);
        let delegate = PickerDelegate::new(mtm);
        picker.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        // The picker holds its delegate weakly; one per picker, kept (they are tiny).
        std::mem::forget(delegate);
        vc.presentViewController_animated_completion(&picker, true, None);
    });
}

/// A link to the browser (or the app it belongs to), a file to the share sheet.
pub fn open(target: &OsStr) -> io::Result<()> {
    let s = target.to_string_lossy().to_string();
    let is_link = ["https://", "http://", "mailto:", "n0te://"].iter().any(|p| s.to_ascii_lowercase().starts_with(p));
    if !is_link && !std::path::Path::new(&s).exists() {
        return Err(io::Error::new(io::ErrorKind::NotFound, s));
    }
    on_main(move |mtm| {
        if is_link {
            let Some(url) = NSURL::URLWithString(&NSString::from_str(&s)) else { return };
            let app = UIApplication::sharedApplication(mtm);
            let done = block2::RcBlock::new(|ok: objc2::runtime::Bool| eprintln!("n0te: link handed to iOS: {}", if ok.as_bool() { "opened" } else { "not opened" }));
            // SAFETY: an empty options dictionary.
            unsafe { app.openURL_options_completionHandler(&url, &objc2_foundation::NSDictionary::new(), Some(&done)) };
        } else {
            share(mtm, &s);
        }
    });
    Ok(())
}

/// The share sheet for the file at `path`, as a popover from the middle of the window's
/// bottom edge (iPad).
fn share(mtm: MainThreadMarker, path: &str) {
    let Some(vc) = presenter(mtm) else { return };
    let url = NSURL::fileURLWithPath(&NSString::from_str(path));
    let items: Retained<NSArray<AnyObject>> = NSArray::from_retained_slice(&[Retained::into_super(Retained::into_super(url))]);
    // SAFETY: the items are NSURLs, which the share sheet takes.
    let sheet = unsafe { UIActivityViewController::initWithActivityItems_applicationActivities(UIActivityViewController::alloc(mtm), &items, None) };
    if let (Some(pop), Some(view)) = (sheet.popoverPresentationController(), imp::view(mtm)) {
        let b = view.bounds();
        pop.setSourceView(Some(view));
        pop.setSourceRect(CGRect { origin: CGPoint { x: b.size.width / 2.0, y: b.size.height - 40.0 }, size: CGSize { width: 1.0, height: 1.0 } });
    }
    let shown = block2::RcBlock::new(|| eprintln!("n0te: share sheet shown"));
    vc.presentViewController_animated_completion(&sheet, true, Some(&shown));
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "N0teFolderPickerDelegate"]
    struct FolderPickerDelegate;

    unsafe impl NSObjectProtocol for FolderPickerDelegate {}

    unsafe impl UIDocumentPickerDelegate for FolderPickerDelegate {
        #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
        fn picked(&self, _picker: &UIDocumentPickerViewController, urls: &NSArray<NSURL>) {
            let Some(url) = urls.iter().next() else { return };
            // The picker lends the folder: the bookmark is made while that lasts.
            // SAFETY: plain calls on a file URL; balanced below.
            let scoped = unsafe { url.startAccessingSecurityScopedResource() };
            let bookmark = super::cloudio::bookmark(&url);
            let path = url.path().map(|p| p.to_string()).unwrap_or_default();
            let name = url.lastPathComponent().map(|n| n.to_string()).unwrap_or_default();
            if scoped {
                unsafe { url.stopAccessingSecurityScopedResource() };
            }
            match bookmark {
                Some(b) if !path.is_empty() => super::send(Event::Folder { path, bookmark: b, name: format!("iCloud Drive/{name}") }),
                _ => eprintln!("n0te: no bookmark for the picked folder"),
            }
        }

        #[unsafe(method(documentPickerWasCancelled:))]
        fn cancelled(&self, _picker: &UIDocumentPickerViewController) {}
    }
);

impl FolderPickerDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

/// Shows the Files picker for a folder (iCloud Drive for the cloud; "New Folder" is in it).
pub fn pick_folder() {
    on_main(|mtm| {
        let Some(vc) = presenter(mtm) else { return };
        // SAFETY: UTType's constants are plain objects.
        let types = NSArray::from_retained_slice(&[unsafe { objc2_uniform_type_identifiers::UTTypeFolder.retain() }]);
        let picker = UIDocumentPickerViewController::initForOpeningContentTypes_asCopy(UIDocumentPickerViewController::alloc(mtm), &types, false);
        picker.setAllowsMultipleSelection(false);
        let delegate = FolderPickerDelegate::new(mtm);
        picker.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        std::mem::forget(delegate);
        vc.presentViewController_animated_completion(&picker, true, None);
    });
}
