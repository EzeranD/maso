// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::{
    ffi::{CStr, c_int},
    marker::PhantomData,
    mem::zeroed,
    ptr::{self, NonNull},
    slice,
};

use bitflags::bitflags;
use ffmsys::{
    AV_NOPTS_VALUE, AV_SUBTITLE_FLAG_FORCED, AVSubtitle, AVSubtitleRect, AVSubtitleType,
    avsubtitle_free,
};

use crate::util::Rational;

pub struct Subtitle {
    raw: AVSubtitle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RectType {
    None,
    Bitmap,
    Text,
    Ass,
    Unknown,
}

#[derive(Clone, Copy)]
pub struct Rect<'a> {
    ptr: Option<NonNull<AVSubtitleRect>>,
    _subtitle: PhantomData<&'a ()>,
}

pub struct Bitmap<'a> {
    ptr: NonNull<AVSubtitleRect>,
    _subtitle: PhantomData<&'a ()>,
}

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct RectFlags: c_int {
        const FORCED = AV_SUBTITLE_FLAG_FORCED;
    }
}

impl Subtitle {
    pub(crate) fn new() -> Self {
        Self {
            raw: unsafe { zeroed() },
        }
    }

    pub fn start_ms(&self) -> u32 {
        self.raw.start_display_time
    }

    pub fn end_ms(&self) -> u32 {
        self.raw.end_display_time
    }

    pub fn rects(&self) -> impl ExactSizeIterator<Item = Rect<'_>> {
        let rects = if self.raw.rects.is_null() {
            &[]
        } else {
            unsafe { slice::from_raw_parts(self.raw.rects, self.raw.num_rects as usize) }
        };
        rects.iter().map(|&ptr| Rect {
            ptr: NonNull::new(ptr),
            _subtitle: PhantomData,
        })
    }

    pub fn pts(&self) -> Option<i64> {
        (self.raw.pts != AV_NOPTS_VALUE).then_some(self.raw.pts)
    }

    pub fn time_base(&self) -> Rational {
        Rational::MICROSECONDS
    }

    pub unsafe fn take_from_ptr(ptr: *mut AVSubtitle) -> Option<Self> {
        let ptr = NonNull::new(ptr)?;
        let raw = unsafe { ptr.as_ptr().read() };
        unsafe { ptr.as_ptr().write(zeroed()) };
        Some(Self { raw })
    }

    pub fn as_ptr(&self) -> *const AVSubtitle {
        &raw const self.raw
    }

    pub(crate) fn as_mut_ptr(&mut self) -> *mut AVSubtitle {
        &raw mut self.raw
    }
}

unsafe impl Send for Subtitle {}

impl Drop for Subtitle {
    fn drop(&mut self) {
        unsafe { avsubtitle_free(&raw mut self.raw) };
    }
}

impl<'a> Rect<'a> {
    pub fn bitmap(&self) -> Option<Bitmap<'a>> {
        let ptr = self.ptr?;
        if self.rect_type() != RectType::Bitmap
            && unsafe { (*ptr.as_ptr()).data[0].is_null() && (*ptr.as_ptr()).data[1].is_null() }
        {
            return None;
        }
        Some(Bitmap {
            ptr,
            _subtitle: PhantomData,
        })
    }

    pub fn flags(&self) -> RectFlags {
        let Some(ptr) = self.ptr else {
            return RectFlags::empty();
        };
        RectFlags::from_bits_retain(unsafe { (*ptr.as_ptr()).flags })
    }

    pub fn rect_type(&self) -> RectType {
        let Some(ptr) = self.ptr else {
            return RectType::Unknown;
        };
        let value = unsafe { (&raw const (*ptr.as_ptr()).type_).cast::<u32>().read() };
        match value {
            x if x == AVSubtitleType::SUBTITLE_NONE as u32 => RectType::None,
            x if x == AVSubtitleType::SUBTITLE_BITMAP as u32 => RectType::Bitmap,
            x if x == AVSubtitleType::SUBTITLE_TEXT as u32 => RectType::Text,
            x if x == AVSubtitleType::SUBTITLE_ASS as u32 => RectType::Ass,
            _ => RectType::Unknown,
        }
    }

    pub fn text(&self) -> Option<&'a str> {
        unsafe {
            let ptr = self.ptr?;
            let text = (*ptr.as_ptr()).text;
            if text.is_null() {
                return None;
            }
            CStr::from_ptr(text).to_str().ok()
        }
    }

    pub fn text_bytes(&self) -> Option<&'a [u8]> {
        unsafe {
            let ptr = self.ptr?;
            let text = (*ptr.as_ptr()).text;
            if text.is_null() {
                return None;
            }
            Some(CStr::from_ptr(text).to_bytes())
        }
    }

    pub fn ass(&self) -> Option<&'a str> {
        unsafe {
            let ptr = self.ptr?;
            let ass = (*ptr.as_ptr()).ass;
            if ass.is_null() {
                return None;
            }
            CStr::from_ptr(ass).to_str().ok()
        }
    }

    pub fn ass_bytes(&self) -> Option<&'a [u8]> {
        unsafe {
            let ptr = self.ptr?;
            let ass = (*ptr.as_ptr()).ass;
            if ass.is_null() {
                return None;
            }
            Some(CStr::from_ptr(ass).to_bytes())
        }
    }

    pub fn as_ptr(&self) -> *const AVSubtitleRect {
        self.ptr.map_or(ptr::null(), |ptr| ptr.as_ptr())
    }
}

impl<'a> Bitmap<'a> {
    pub fn x(&self) -> i32 {
        unsafe { (*self.ptr.as_ptr()).x }
    }

    pub fn y(&self) -> i32 {
        unsafe { (*self.ptr.as_ptr()).y }
    }

    pub fn width(&self) -> u32 {
        unsafe { (*self.ptr.as_ptr()).w.max(0) as u32 }
    }

    pub fn height(&self) -> u32 {
        unsafe { (*self.ptr.as_ptr()).h.max(0) as u32 }
    }

    pub fn color_count(&self) -> usize {
        unsafe { (*self.ptr.as_ptr()).nb_colors.max(0) as usize }
    }

    pub fn pixels(&self) -> Option<&'a [u8]> {
        let width = self.width() as usize;
        let height = self.height() as usize;
        let stride = usize::try_from(self.stride(0)?).ok()?;
        let len = stride
            .checked_mul(height.checked_sub(1)?)?
            .checked_add(width)?;
        let data = unsafe { (*self.ptr.as_ptr()).data[0] };
        if data.is_null() || width == 0 || stride < width || len > isize::MAX as usize {
            return None;
        }
        Some(unsafe { slice::from_raw_parts(data, len) })
    }

    pub fn palette(&self) -> Option<&'a [u8]> {
        let count = self.color_count();
        let data = unsafe { (*self.ptr.as_ptr()).data[1] };
        if data.is_null() || !(1..=256).contains(&count) {
            return None;
        }
        Some(unsafe { slice::from_raw_parts(data, count * 4) })
    }

    pub fn stride(&self, index: usize) -> Option<i32> {
        unsafe { (*self.ptr.as_ptr()).linesize.get(index).copied() }
    }
}
