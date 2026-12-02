//! The iPad's cameras through AVFoundation: an `AVCaptureSession` whose video data output hands
//! BGRA frames to a delegate on a queue of its own; the camera thread takes the newest one.
//! The front camera is the one facing the person (mirrored in the preview), the back camera
//! is the one to hold up to a code on another screen. iPadOS asks once whether n0te may use the
//! camera (the app's Info.plist says why: NSCameraUsageDescription).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_av_foundation::{
    AVAuthorizationStatus, AVCaptureConnection, AVCaptureDevice, AVCaptureDeviceDiscoverySession, AVCaptureDeviceInput, AVCaptureDevicePosition, AVCaptureDeviceTypeBuiltInWideAngleCamera,
    AVCaptureOutput, AVCaptureSession, AVCaptureSessionPreset1280x720, AVCaptureVideoDataOutput, AVCaptureVideoDataOutputSampleBufferDelegate, AVMediaTypeVideo,
};
use objc2_core_media::CMSampleBuffer;
use objc2_core_video::{CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress, kCVPixelBufferPixelFormatTypeKey, kCVPixelFormatType_32BGRA};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSObject, NSObjectProtocol, NSString};

use super::{CameraInfo, Facing, Frame};
use crate::i18n::tr;

/// Nothing to set up per thread here.
pub struct Apartment;

pub fn enter_thread() -> Apartment {
    Apartment
}

/// A camera frame as it came: width, height, row stride, BGRA bytes.
type Raw = (usize, usize, usize, Vec<u8>);

struct SinkIvars {
    latest: Arc<Mutex<Option<Raw>>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop.
    #[unsafe(super(NSObject))]
    #[name = "N0teCameraSink"]
    #[ivars = SinkIvars]
    struct Sink;

    unsafe impl NSObjectProtocol for Sink {}

    unsafe impl AVCaptureVideoDataOutputSampleBufferDelegate for Sink {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        fn frame(&self, _output: &AVCaptureOutput, buffer: &CMSampleBuffer, _connection: &AVCaptureConnection) {
            // SAFETY: a live sample buffer for the length of this call.
            let Some(image) = (unsafe { buffer.image_buffer() }) else { return };
            // SAFETY: a pixel buffer of the frame; unlocked below.
            if unsafe { CVPixelBufferLockBaseAddress(&image, CVPixelBufferLockFlags::ReadOnly) } != 0 {
                return;
            }
            let (w, h, stride) = (CVPixelBufferGetWidth(&image), CVPixelBufferGetHeight(&image), CVPixelBufferGetBytesPerRow(&image));
            let base = CVPixelBufferGetBaseAddress(&image) as *const u8;
            if !base.is_null() && w > 0 && h > 0 && stride >= w * 4 {
                // SAFETY: the locked buffer holds `h` rows of `stride` bytes.
                let bytes = unsafe { std::slice::from_raw_parts(base, stride * h) }.to_vec();
                if let Ok(mut l) = self.ivars().latest.lock() {
                    *l = Some((w, h, stride, bytes));
                }
            }
            unsafe { CVPixelBufferUnlockBaseAddress(&image, CVPixelBufferLockFlags::ReadOnly) };
        }
    }
);

fn describe_denied() -> String {
    tr("n0te darf die Kamera nicht benutzen: Einstellungen → n0te → Kamera einschalten").to_string()
}

/// Asks once whether n0te may use the camera (blocks this thread until the person answered).
fn allowed() -> Result<(), String> {
    // SAFETY: AVFoundation's constant.
    let Some(video) = (unsafe { AVMediaTypeVideo }) else { return Err(tr("Keine Kamera gefunden").into()) };
    match unsafe { AVCaptureDevice::authorizationStatusForMediaType(video) } {
        AVAuthorizationStatus::Authorized => Ok(()),
        AVAuthorizationStatus::NotDetermined => {
            let (tx, rx) = std::sync::mpsc::channel::<bool>();
            let tx = Mutex::new(tx);
            let block = block2::RcBlock::new(move |ok: objc2::runtime::Bool| {
                if let Ok(tx) = tx.lock() {
                    let _ = tx.send(ok.as_bool());
                }
            });
            unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(video, &block) };
            match rx.recv_timeout(Duration::from_secs(120)) {
                Ok(true) => Ok(()),
                _ => Err(describe_denied()),
            }
        }
        _ => Err(describe_denied()),
    }
}

/// The cameras (front and back).
pub fn cameras() -> Result<Vec<CameraInfo>, String> {
    allowed()?;
    // SAFETY: AVFoundation's constants and a discovery session for built-in cameras.
    let devices = unsafe {
        let types = NSArray::from_slice(&[AVCaptureDeviceTypeBuiltInWideAngleCamera]);
        AVCaptureDeviceDiscoverySession::discoverySessionWithDeviceTypes_mediaType_position(&types, AVMediaTypeVideo, AVCaptureDevicePosition::Unspecified).devices()
    };
    Ok(devices
        .iter()
        .map(|d| {
            // SAFETY: plain getters of a device.
            let (id, name, pos) = unsafe { (d.uniqueID().to_string(), d.localizedName().to_string(), d.position()) };
            let facing = match pos {
                AVCaptureDevicePosition::Front => Facing::Front,
                AVCaptureDevicePosition::Back => Facing::Back,
                _ => Facing::Unknown,
            };
            CameraInfo { id, name, facing }
        })
        .collect())
}

pub struct Camera {
    session: Retained<AVCaptureSession>,
    latest: Arc<Mutex<Option<Raw>>>,
    // Kept while the session runs (the output holds its delegate weakly).
    _sink: Retained<Sink>,
}

// SAFETY: AVCaptureSession may be used from any thread (Apple asks for a background thread
// for startRunning / stopRunning); the sink is only touched by AVFoundation's queue.
unsafe impl Send for Camera {}

impl Camera {
    pub fn open(info: &CameraInfo) -> Result<Camera, String> {
        let fail = |what: &str| crate::i18n::trf("Kamera: {}", &[&what]);
        unsafe {
            let device = AVCaptureDevice::deviceWithUniqueID(&NSString::from_str(&info.id)).ok_or_else(|| tr("Keine Kamera gefunden").to_string())?;
            let input = AVCaptureDeviceInput::deviceInputWithDevice_error(&device).map_err(|e| fail(&e.localizedDescription().to_string()))?;
            let session = AVCaptureSession::new();
            session.beginConfiguration();
            if session.canSetSessionPreset(AVCaptureSessionPreset1280x720) {
                session.setSessionPreset(AVCaptureSessionPreset1280x720);
            }
            if !session.canAddInput(&input) {
                return Err(tr("Die Kamera wird gerade von einer anderen App benutzt").into());
            }
            session.addInput(&input);
            let output = AVCaptureVideoDataOutput::new();
            let key: &NSString = &*(kCVPixelBufferPixelFormatTypeKey as *const objc2_core_foundation::CFString as *const NSString);
            let format = NSNumber::new_u32(kCVPixelFormatType_32BGRA);
            let settings: Retained<NSDictionary<NSString, AnyObject>> = NSDictionary::from_retained_objects(&[key], &[Retained::into_super(Retained::into_super(Retained::into_super(format)))]);
            output.setVideoSettings(Some(&settings));
            output.setAlwaysDiscardsLateVideoFrames(true);
            let latest = Arc::new(Mutex::new(None));
            let sink = Sink::alloc().set_ivars(SinkIvars { latest: latest.clone() });
            let sink: Retained<Sink> = msg_send![super(sink), init];
            let queue = dispatch2::DispatchQueue::new("n0te-camera", None);
            output.setSampleBufferDelegate_queue(Some(ProtocolObject::from_ref(&*sink)), Some(&queue));
            if !session.canAddOutput(&output) {
                return Err(fail("output"));
            }
            session.addOutput(&output);
            session.commitConfiguration();
            session.startRunning();
            Ok(Camera { session, latest, _sink: sink })
        }
    }

    /// The newest frame since the last call (None: none yet).
    pub fn frame(&mut self, mirror: bool) -> Result<Option<Frame>, String> {
        let raw = self.latest.lock().ok().and_then(|mut l| l.take());
        Ok(raw.and_then(|(w, h, stride, bytes)| Frame::from_bgra(&bytes, w, h, stride, mirror)))
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        // SAFETY: stops the session this camera started.
        unsafe { self.session.stopRunning() };
    }
}
