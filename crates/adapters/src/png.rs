use crate::{Fault, Status};
use std::ffi::c_void;

type Ref = *const c_void;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDataCreate(allocator: Ref, bytes: *const u8, length: isize) -> Ref;
    fn CFDataGetLength(data: Ref) -> isize;
    fn CFRelease(object: Ref);
}

#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    fn CGImageSourceCreateWithData(data: Ref, options: Ref) -> Ref;
    fn CGImageSourceGetStatusAtIndex(source: Ref, index: usize) -> i32;
    fn CGImageSourceCreateImageAtIndex(source: Ref, index: usize, options: Ref) -> Ref;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGImageGetWidth(image: Ref) -> usize;
    fn CGImageGetHeight(image: Ref) -> usize;
    fn CGImageGetDataProvider(image: Ref) -> Ref;
    fn CGDataProviderCopyData(provider: Ref) -> Ref;
    static kCGColorSpaceSRGB: Ref;
    fn CGColorSpaceCreateWithName(name: Ref) -> Ref;
    fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: Ref,
        bitmap_info: u32,
    ) -> Ref;
    fn CGContextDrawImage(context: Ref, rect: Rect, image: Ref);
}

// CGRect on the supported 64-bit macOS targets.
#[repr(C)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

struct Owned(Ref);

impl Owned {
    fn new(object: Ref) -> Result<Self, Fault> {
        if object.is_null() {
            return Err(malformed());
        }
        Ok(Self(object))
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: this wrapper owns one non-null Create/Copy reference.
        unsafe { CFRelease(self.0) }
    }
}

fn malformed() -> Fault {
    Fault::new(
        Status::MalformedOutput,
        "PNG did not decode at the declared dimensions",
    )
}

pub(crate) fn decode(bytes: &[u8], width: u32, height: u32) -> Result<(), Fault> {
    decoded_image(bytes, width, height).map(drop)
}

fn decoded_image(bytes: &[u8], width: u32, height: u32) -> Result<Owned, Fault> {
    let mut header = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    header.extend(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    // Bound decoded storage before passing provider bytes to ImageIO.
    if !bytes.starts_with(&header)
        || width == 0
        || height == 0
        || u64::from(width) * u64::from(height) > 16_777_216
        || !bytes.ends_with(b"\0\0\0\0IEND\xaeB\x60\x82")
    {
        return Err(malformed());
    }
    let null = std::ptr::null();
    // SAFETY: bytes is a live slice, bounded by the adapter. Each Create/Copy result
    // is checked before use and retained by Owned. The borrowed provider lives with image.
    unsafe {
        let data = Owned::new(CFDataCreate(null, bytes.as_ptr(), bytes.len() as isize))?;
        let source = Owned::new(CGImageSourceCreateWithData(data.0, null))?;
        let image = Owned::new(CGImageSourceCreateImageAtIndex(source.0, 0, null))?;
        let provider = CGImageGetDataProvider(image.0);
        if provider.is_null() {
            return Err(malformed());
        }
        let pixels = Owned::new(CGDataProviderCopyData(provider))?;
        if CGImageSourceGetStatusAtIndex(source.0, 0) != 0
            || CGImageGetWidth(image.0) != width as usize
            || CGImageGetHeight(image.0) != height as usize
            || CFDataGetLength(pixels.0)
                < (u64::from(width) * u64::from(height)).div_ceil(8) as isize
        {
            return Err(malformed());
        }
        Ok(image)
    }
}

/// Decode an Engine PNG into opaque sRGB bytes with a padding byte after each pixel.
pub fn decode_png_rgbx(bytes: &[u8], width: u32, height: u32) -> Result<Vec<u8>, Fault> {
    let image = decoded_image(bytes, width, height)?;
    let stride = width as usize * 4;
    let mut pixels = vec![0; stride * height as usize];
    // SAFETY: the context borrows the live, correctly sized pixel buffer and drops
    // before it. The color space and image are owned Create references.
    unsafe {
        let color = Owned::new(CGColorSpaceCreateWithName(kCGColorSpaceSRGB))?;
        // kCGBitmapByteOrder32Big | kCGImageAlphaNoneSkipLast (R, G, B, padding).
        let context = Owned::new(CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            width as usize,
            height as usize,
            8,
            stride,
            color.0,
            (4 << 12) | 5,
        ))?;
        CGContextDrawImage(
            context.0,
            Rect {
                x: 0.0,
                y: 0.0,
                width: f64::from(width),
                height: f64::from(height),
            },
            image.0,
        );
    }
    Ok(pixels)
}
