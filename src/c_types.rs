#![allow(nonstandard_style)]
// Copyright (c) 1997-2025 Eric S. Raymond
// Copyright (c) 2026 Google LLC
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.

#[allow(unused, nonstandard_style)]
mod c_types_gen {
    include!(concat!(env!("OUT_DIR"), "/c_types_gen.rs"));
}

pub use c_types_gen::{
    GifByteType, GifColorType, GifPixelType, GifPrefixType, GifRecordType, GifWord,
    GraphicsControlBlock, APPLICATION_EXT_FUNC_CODE, COMMENT_EXT_FUNC_CODE, CONTINUE_EXT_FUNC_CODE,
    DISPOSAL_UNSPECIFIED, D_GIF_ERR_CLOSE_FAILED, D_GIF_ERR_DATA_TOO_BIG, D_GIF_ERR_EOF_TOO_SOON,
    D_GIF_ERR_IMAGE_DEFECT, D_GIF_ERR_NOT_ENOUGH_MEM, D_GIF_ERR_NOT_GIF_FILE,
    D_GIF_ERR_NOT_READABLE, D_GIF_ERR_NO_COLOR_MAP, D_GIF_ERR_NO_IMAG_DSCR, D_GIF_ERR_NO_SCRN_DSCR,
    D_GIF_ERR_OPEN_FAILED, D_GIF_ERR_READ_FAILED, D_GIF_ERR_WRONG_RECORD, D_GIF_SUCCEEDED,
    E_GIF_ERR_CLOSE_FAILED, E_GIF_ERR_DATA_TOO_BIG, E_GIF_ERR_DISK_IS_FULL,
    E_GIF_ERR_HAS_IMAG_DSCR, E_GIF_ERR_HAS_SCRN_DSCR, E_GIF_ERR_NOT_ENOUGH_MEM,
    E_GIF_ERR_NOT_WRITEABLE, E_GIF_ERR_NO_COLOR_MAP, E_GIF_ERR_OPEN_FAILED, E_GIF_ERR_WRITE_FAILED,
    E_GIF_SUCCEEDED, GIF87_STAMP, GIF89_STAMP, GIF_ERROR, GIF_OK, GIF_STAMP, GIF_VERSION_POS,
    GRAPHICS_EXT_FUNC_CODE, NO_TRANSPARENT_COLOR, PLAINTEXT_EXT_FUNC_CODE,
};
use safer_cffi::{CBufPtr, CVecRefMut, OwnedCBufPtr};
use std::os::raw::c_int;
use std::os::raw::c_void;

// Box<T> / Option<Box<T>> for single-element pointers (auto-drop)
// CBufPtr<T> / OwnedCBufPtr<T> for array pointers
//
// # Raw Slice Memory Invariant
//
// All raw-pointer-backed arrays in this crate maintain `len == capacity`
// at all times.
//
// ---------------------------------------------------------------------------
//  ColorMapObject
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Debug)]
pub struct ColorMapObject {
    pub ColorCount: c_int,
    pub BitsPerPixel: c_int,
    pub SortFlag: bool,
    // Safety invariant: the length of this array is `ColorCount`.
    pub Colors: OwnedCBufPtr<GifColorType>,
}

// Array accessors
impl ColorMapObject {
    pub fn colors(&self) -> &[GifColorType] {
        // SAFETY: the length of `Colors` is `ColorCount`.
        unsafe { self.Colors.with_len(self.ColorCount) }
    }

    pub fn colors_mut(&mut self) -> &mut [GifColorType] {
        // SAFETY: the length of `Colors` is `ColorCount`.
        unsafe { self.Colors.with_len_mut(self.ColorCount) }
    }

    /// Reads `SortFlag` as a raw byte and normalizes it to `bool` (`!= 0`).
    ///
    /// Reading via `*const u8` avoids Rust's `{0, 1}` validity invariant on `bool` if a C caller
    /// populated `SortFlag` with a non-`{0, 1}` byte. Callers that must tolerate an uninitialized
    /// `SortFlag` byte should use [`Self::clone_without_sort_flag`] so `SortFlag` is never read.
    pub(crate) fn sort_flag(&self) -> bool {
        // SAFETY: `self` is a valid shared reference to `ColorMapObject`, so
        // `addr_of!(self.SortFlag)` is non-null, properly aligned for `u8` (alignment 1), and
        // valid for a 1-byte read (`size_of::<bool>() == 1`). Casting to `*const u8` avoids
        // Rust's `{0, 1}` validity requirement on `bool` when C callers pass non-canonical bytes.
        unsafe { core::ptr::addr_of!(self.SortFlag).cast::<u8>().read() != 0 }
    }

    /// Clones `ColorCount`, `BitsPerPixel`, and `Colors`, resetting `SortFlag` to `false` without
    /// reading `self.SortFlag`.
    ///
    /// Matches C's `GifMakeMapObject(cm->ColorCount, cm->Colors)` and tolerates uninitialized or
    /// non-`{0, 1}` `SortFlag` bytes from C callers.
    pub(crate) fn clone_without_sort_flag(&self) -> Self {
        Self {
            ColorCount: self.ColorCount,
            BitsPerPixel: self.BitsPerPixel,
            SortFlag: false,
            Colors: OwnedCBufPtr::clone_from_slice(self.colors()),
        }
    }
}

impl Clone for ColorMapObject {
    fn clone(&self) -> Self {
        Self {
            ColorCount: self.ColorCount,
            BitsPerPixel: self.BitsPerPixel,
            SortFlag: self.sort_flag(),
            Colors: OwnedCBufPtr::clone_from_slice(self.colors()),
        }
    }
}

/// Error returned when a color count is not a valid power of 2.
#[derive(Debug)]
pub struct InvalidColorCount;

impl ColorMapObject {
    /// Create a new zeroed color map.
    ///
    /// `color_count` must be a power of 2 from 2 to 512. Like C's `GifMakeMapObject`, this
    /// accepts 512 because `GifBitSize` returns 9 for anything above 256, which
    /// `GifUnionColorMap` relies on for its scratch map when given a 256-color input.
    pub fn new(color_count: c_int) -> Result<Self, InvalidColorCount> {
        if !(0..=512).contains(&color_count) {
            return Err(InvalidColorCount);
        }
        let stack_colors: [GifColorType; 512] =
            std::array::from_fn(|_| GifColorType { Red: 0, Green: 0, Blue: 0 });
        Self::from_slice(&stack_colors[..color_count as usize])
    }

    /// Create a new color map from an existing slice of colors.
    ///
    /// `src.len()` must be a power of 2 from 2 to 512.
    pub fn from_slice(src: &[GifColorType]) -> Result<Self, InvalidColorCount> {
        let color_count = c_int::try_from(src.len()).map_err(|_| InvalidColorCount)?;
        let bits = Self::bit_size(color_count);
        if color_count != (1 << bits) {
            return Err(InvalidColorCount);
        }
        let colors = OwnedCBufPtr::try_clone_from_slice(src).map_err(|_| InvalidColorCount)?;
        Ok(Self { ColorCount: color_count, BitsPerPixel: bits, SortFlag: false, Colors: colors })
    }
}

// ---------------------------------------------------------------------------
//  GifImageDesc
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Debug)]
pub struct GifImageDesc {
    pub Left: GifWord,
    pub Top: GifWord,
    pub Width: GifWord,
    pub Height: GifWord,
    pub Interlace: bool,
    pub ColorMap: Option<Box<ColorMapObject>>,
}

impl GifImageDesc {
    /// Reads `Interlace` as a raw byte and normalizes it to `bool` (`!= 0`).
    pub(crate) fn interlace(&self) -> bool {
        // SAFETY: `self` is a valid shared reference to `GifImageDesc`, so
        // `addr_of!(self.Interlace)` is non-null, properly aligned for `u8` (alignment 1), and
        // valid for a 1-byte read (`size_of::<bool>() == 1`). Casting to `*const u8` avoids
        // Rust's `{0, 1}` validity requirement on `bool` when C callers pass non-canonical bytes.
        unsafe { core::ptr::addr_of!(self.Interlace).cast::<u8>().read() != 0 }
    }
}

impl Clone for GifImageDesc {
    fn clone(&self) -> Self {
        Self {
            Left: self.Left,
            Top: self.Top,
            Width: self.Width,
            Height: self.Height,
            Interlace: self.interlace(),
            ColorMap: self.ColorMap.as_deref().map(|cm| Box::new(cm.clone_without_sort_flag())),
        }
    }
}

/// Reads `GraphicsControlBlock::UserInputFlag` as a raw byte and normalizes it to `bool` (`!= 0`).
pub(crate) fn gcb_user_input_flag(gcb: &GraphicsControlBlock) -> bool {
    // SAFETY: `gcb` is a valid shared reference to `GraphicsControlBlock`, so
    // `addr_of!(gcb.UserInputFlag)` is non-null, properly aligned for `u8` (alignment 1), and
    // valid for a 1-byte read (`size_of::<bool>() == 1`). Casting to `*const u8` avoids Rust's
    // `{0, 1}` validity requirement on `bool` when C callers pass non-canonical bytes.
    unsafe { core::ptr::addr_of!(gcb.UserInputFlag).cast::<u8>().read() != 0 }
}

// ---------------------------------------------------------------------------
//  ExtensionBlock
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Debug)]
pub struct ExtensionBlock {
    pub ByteCount: c_int,
    // Safety invariant: the length of this array is `ByteCount`.
    pub Bytes: OwnedCBufPtr<GifByteType>,
    pub Function: c_int,
}

// Array accessors
impl ExtensionBlock {
    pub fn bytes(&self) -> &[u8] {
        // SAFETY: the length of `Bytes` is `ByteCount`.
        unsafe { self.Bytes.with_len(self.ByteCount) }
    }

    pub fn bytes_mut(&mut self) -> &mut [u8] {
        // SAFETY: the length of `Bytes` is `ByteCount`.
        unsafe { self.Bytes.with_len_mut(self.ByteCount) }
    }
}

impl Clone for ExtensionBlock {
    fn clone(&self) -> Self {
        Self {
            ByteCount: self.ByteCount,
            Bytes: OwnedCBufPtr::clone_from_slice(self.bytes()),
            Function: self.Function,
        }
    }
}

impl ExtensionBlock {
    pub fn try_new(function: c_int, data: &[u8]) -> Result<Self, safer_cffi::AllocError> {
        let byte_count = c_int::try_from(data.len()).map_err(|_| safer_cffi::AllocError)?;
        let bytes = OwnedCBufPtr::try_clone_from_slice(data)?;
        Ok(Self { Function: function, ByteCount: byte_count, Bytes: bytes })
    }
}

// ---------------------------------------------------------------------------
//  SavedImage
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Debug)]
pub struct SavedImage {
    pub ImageDesc: GifImageDesc,
    // Safety invariant: When the image dimensions are valid (1..=65535), the length of this array
    // is `SavedImage::size`, which is equal to `ImageDesc.Width * ImageDesc.Height`.
    pub RasterBits: OwnedCBufPtr<GifByteType>,
    pub ExtensionBlockCount: c_int,
    // Safety invariant: the length of this array is `ExtensionBlockCount`.
    pub ExtensionBlocks: CBufPtr<ExtensionBlock>,
}

// Array accessors
impl SavedImage {
    /// Returns the validated size of the raster bits in bytes, or `None` if the image
    /// dimensions are out of range (0 or >65535).
    pub fn size(&self) -> Option<c_int> {
        match (self.ImageDesc.Width, self.ImageDesc.Height) {
            (1..=65535, 1..=65535) => self.ImageDesc.Width.checked_mul(self.ImageDesc.Height),
            _ => None,
        }
    }

    pub fn raster_bits(&self) -> &[u8] {
        let size = self.size().unwrap_or(0);
        // SAFETY: the length of `RasterBits` is `SavedImage::size`.
        // `CBufPtr::with_len` only has safety preconditions if size > 0.
        unsafe { self.RasterBits.with_len(size) }
    }

    pub fn raster_bits_mut(&mut self) -> &mut [u8] {
        let size = self.size().unwrap_or(0);
        // SAFETY: the length of `RasterBits` is `SavedImage::size`.
        // `CBufPtr::with_len_mut` only has safety preconditions if size > 0.
        unsafe { self.RasterBits.with_len_mut(size) }
    }

    pub fn raster_bits_row_mut(&mut self, row: usize) -> Option<&mut [u8]> {
        let start = row.checked_mul(self.ImageDesc.Width as usize)?;
        let end = start.checked_add(self.ImageDesc.Width as usize)?;
        self.raster_bits_mut().get_mut(start..end)
    }

    pub fn extension_blocks(&self) -> &[ExtensionBlock] {
        // SAFETY: the length of `ExtensionBlocks` is `ExtensionBlockCount`.
        unsafe { self.ExtensionBlocks.with_len(self.ExtensionBlockCount) }
    }

    pub fn extension_blocks_mut(&mut self) -> &mut [ExtensionBlock] {
        // SAFETY: the length of `ExtensionBlocks` is `ExtensionBlockCount`.
        unsafe { self.ExtensionBlocks.with_len_mut(self.ExtensionBlockCount) }
    }

    pub fn extension_blocks_vec(&mut self) -> CVecRefMut<'_, ExtensionBlock, c_int> {
        // SAFETY: the length of `ExtensionBlocks` is `ExtensionBlockCount`.
        unsafe { self.ExtensionBlocks.as_vec_mut(&mut self.ExtensionBlockCount) }
    }
}

impl Drop for SavedImage {
    fn drop(&mut self) {
        self.extension_blocks_vec().clear();
    }
}

impl Clone for SavedImage {
    fn clone(&self) -> Self {
        Self {
            ImageDesc: self.ImageDesc.clone(),
            RasterBits: OwnedCBufPtr::clone_from_slice(self.raster_bits()),
            ExtensionBlockCount: self.ExtensionBlockCount,
            ExtensionBlocks: CBufPtr::clone_and_leak(self.extension_blocks()),
        }
    }
}

impl SavedImage {
    pub fn new(desc: GifImageDesc) -> Self {
        Self {
            ImageDesc: desc,
            RasterBits: OwnedCBufPtr::null(),
            ExtensionBlockCount: 0,
            ExtensionBlocks: CBufPtr::null(),
        }
    }
}

// ---------------------------------------------------------------------------
//  GifFileType
// ---------------------------------------------------------------------------

#[repr(C)]
pub struct GifFileType {
    pub SWidth: GifWord,
    pub SHeight: GifWord,
    pub SColorResolution: GifWord,
    pub SBackGroundColor: GifWord,
    pub AspectByte: GifByteType,
    pub SColorMap: Option<Box<ColorMapObject>>,
    pub ImageCount: c_int,
    pub Image: GifImageDesc,
    // Safety invariant: the length of this array is `ImageCount`.
    pub SavedImages: CBufPtr<SavedImage>,
    pub ExtensionBlockCount: c_int,
    // Safety invariant: the length of this array is `ExtensionBlockCount`.
    pub ExtensionBlocks: CBufPtr<ExtensionBlock>,
    pub Error: c_int,
    pub UserData: UserData,
    pub Private: Box<crate::private::GifFilePrivateType>,
}

// Array accessors
impl GifFileType {
    pub fn saved_images(&self) -> &[SavedImage] {
        // SAFETY: the length of `SavedImages` is `ImageCount`.
        unsafe { self.SavedImages.with_len(self.ImageCount) }
    }

    pub fn saved_images_mut(&mut self) -> &mut [SavedImage] {
        // SAFETY: the length of `SavedImages` is `ImageCount`.
        unsafe { self.SavedImages.with_len_mut(self.ImageCount) }
    }

    pub fn saved_images_vec(&mut self) -> CVecRefMut<'_, SavedImage, c_int> {
        // SAFETY: the length of `SavedImages` is `ImageCount`.
        unsafe { self.SavedImages.as_vec_mut(&mut self.ImageCount) }
    }

    pub fn extension_blocks(&self) -> &[ExtensionBlock] {
        // SAFETY: the length of `ExtensionBlocks` is `ExtensionBlockCount`.
        unsafe { self.ExtensionBlocks.with_len(self.ExtensionBlockCount) }
    }

    pub fn extension_blocks_vec(&mut self) -> CVecRefMut<'_, ExtensionBlock, c_int> {
        // SAFETY: the length of `ExtensionBlocks` is `ExtensionBlockCount`.
        unsafe { self.ExtensionBlocks.as_vec_mut(&mut self.ExtensionBlockCount) }
    }
}

impl Drop for GifFileType {
    fn drop(&mut self) {
        self.saved_images_vec().clear();
        self.extension_blocks_vec().clear();
    }
}

impl GifFileType {
    /// Create a new, zeroed `GifFileType` with the given private state and user data.
    ///
    /// Shared by both the decoder (`dgif_open`) and encoder (`egif_open`)
    /// open paths, ensuring they stay in sync.
    pub(crate) fn new(
        private: Box<crate::private::GifFilePrivateType>,
        user_data: *mut c_void,
    ) -> Self {
        Self {
            SWidth: 0,
            SHeight: 0,
            SColorResolution: 0,
            SBackGroundColor: 0,
            AspectByte: 0,
            SColorMap: None,
            ImageCount: 0,
            Image: GifImageDesc {
                Left: 0,
                Top: 0,
                Width: 0,
                Height: 0,
                Interlace: false,
                ColorMap: None,
            },
            SavedImages: CBufPtr::null(),
            ExtensionBlockCount: 0,
            ExtensionBlocks: CBufPtr::null(),
            Error: 0,
            UserData: UserData(user_data),
            Private: private,
        }
    }

    /// Convert a `Result<(), GifError>` into the C-style `GIF_OK` / `GIF_ERROR`
    /// return code, setting `self.Error` on the error path.
    pub fn result_to_status(&mut self, result: Result<(), crate::err::GifError>) -> c_int {
        match result {
            Ok(()) => GIF_OK,
            Err(e) => {
                self.Error = e as c_int;
                GIF_ERROR
            }
        }
    }
}

// ---------------------------------------------------------------------------
//  UserData
// ---------------------------------------------------------------------------

#[repr(transparent)]
pub struct UserData(*mut c_void);

// SAFETY: UserData is a caller-provided opaque pointer that's never used on the Rust side.
unsafe impl Send for UserData {}

// ---------------------------------------------------------------------------
//  Callback wrappers
// ---------------------------------------------------------------------------

/// C: `typedef int (*InputFunc)(GifFileType *, GifByteType *, int);`
pub type InputFunc =
    Option<unsafe extern "C" fn(*mut GifFileType, *mut GifByteType, c_int) -> c_int>;

/// C: `typedef int (*OutputFunc)(GifFileType *, const GifByteType *, int);`
pub type OutputFunc =
    Option<unsafe extern "C" fn(*mut GifFileType, *const GifByteType, c_int) -> c_int>;

/// Wraps an C read callback to centralize the safety decision.
///
/// # Safety Invariants
///
/// - The function pointer is valid for the lifetime of `self`.
/// - The function pointer is safe to call with a valid `GifFileType*` and buffer arguments, i.e. if
///   `*mut GifByteType` is a valid pointer to a writable buffer of at least the given size.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ReadCallback(
    unsafe extern "C" fn(*mut GifFileType, *mut GifByteType, c_int) -> c_int,
);

impl ReadCallback {
    /// # Safety
    /// The caller must guarantee the function pointer upholds the struct's safety invariants.
    pub(crate) unsafe fn new(
        func: unsafe extern "C" fn(*mut GifFileType, *mut GifByteType, c_int) -> c_int,
    ) -> Self {
        Self(func)
    }

    pub(crate) fn read(&self, gif: *mut GifFileType, buf: &mut [u8]) -> c_int {
        // SAFETY: `ReadCallback`'s safety invariants guarantee that `self.0` is safe to call
        // with the given arguments. `buf` is a valid slice, so `buf.as_mut_ptr()` points to
        // a writable buffer of `buf.len()` bytes.
        unsafe { (self.0)(gif, buf.as_mut_ptr(), buf.len() as c_int) }
    }
}

/// Wraps an C write callback to centralize the safety decision.
///
/// # Safety Invariants
///
/// - The function pointer is valid for the lifetime of the GIF handle.
/// - The function pointer is safe to call with a valid `GifFileType*` and buffer arguments, i.e.
///   `*const GifByteType` is a valid pointer to a readable buffer of at least the given size.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WriteCallback(
    unsafe extern "C" fn(*mut GifFileType, *const GifByteType, c_int) -> c_int,
);

impl WriteCallback {
    /// # Safety
    /// The caller must guarantee the function pointer upholds the struct's safety invariants.
    pub(crate) unsafe fn new(
        func: unsafe extern "C" fn(*mut GifFileType, *const GifByteType, c_int) -> c_int,
    ) -> Self {
        Self(func)
    }

    pub(crate) fn write(&self, gif: *mut GifFileType, buf: &[u8]) -> c_int {
        // SAFETY: `WriteCallback`'s safety invariants guarantee that `self.0` is safe to call
        // with the given arguments. `buf` is a valid slice, so `buf.as_ptr()` points to
        // a readable buffer of `buf.len()` bytes.
        unsafe { (self.0)(gif, buf.as_ptr(), buf.len() as c_int) }
    }
}
