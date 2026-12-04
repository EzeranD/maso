// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::{
    ffi::{CStr, c_int},
    fmt,
    marker::PhantomData,
    ptr::NonNull,
};

use bitflags::bitflags;
#[cfg(ffmpeg_6_1)]
use ffmsys::av_frame_replace;
use ffmsys::{
    AV_FRAME_CROP_UNALIGNED, AV_NOPTS_VALUE, AVFrame, AVFrameSideData, AVFrameSideDataType,
    av_frame_alloc, av_frame_clone, av_frame_copy, av_frame_free, av_frame_get_plane_buffer,
    av_frame_get_side_data, av_frame_is_writable, av_frame_make_writable, av_frame_side_data_name,
};
#[cfg(not(ffmpeg_6_1))]
use ffmsys::{av_frame_ref, av_frame_unref};
use snafu::{OptionExt, ResultExt, Snafu};

pub use crate::util::media::{Audio, Video};
use crate::util::{
    Code, Rational, buffer::BufferRef, dictionary::DictionaryRef, media::Kind as MediaKind,
};

pub mod audio;
mod video;
pub use audio::{Data as AudioData, DataKind as AudioDataKind, Packed, Planar, Planes};
pub use video::{Data as VideoData, DataKind as VideoDataKind, MapFlags, Software};
pub(crate) use video::{map_frame, private as video_private};

#[derive(Debug, Snafu)]
pub enum Error {
    #[snafu(display("failed to allocate frame"))]
    Allocate,
    #[snafu(display("failed to clone frame"))]
    Clone,
    #[snafu(display("failed to make frame writable"))]
    MakeWritable { source: Code },
    #[snafu(display("failed to clone into frame"))]
    CloneFrom { source: Code },
    #[snafu(display("failed to copy frame"))]
    Copy { source: Code },
    #[snafu(display("crop was invalid"))]
    InvalidCrop,
    #[snafu(display("failed to crop frame"))]
    ApplyCrop { source: Code },
    #[snafu(display("failed to map hardware frame"))]
    Map { source: Code },
}

pub struct Frame<K: Kind> {
    ptr: NonNull<AVFrame>,
    _kind: PhantomData<K>,
}

pub trait Kind: MediaKind + private::Sealed {}

pub struct SideData<'a> {
    ptr: NonNull<AVFrameSideData>,
    _frame: PhantomData<&'a ()>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SideDataType(AVFrameSideDataType);

bitflags! {
    #[derive(Default)]
    pub struct CropFlags: c_int {
        const UNALIGNED = AV_FRAME_CROP_UNALIGNED as c_int;
    }
}

bitflags! {
    pub struct FrameFlags: c_int {
        const CORRUPT = ffmsys::AV_FRAME_FLAG_CORRUPT;
        const KEY = ffmsys::AV_FRAME_FLAG_KEY;
        const DISCARD = ffmsys::AV_FRAME_FLAG_DISCARD;
        const INTERLACED = ffmsys::AV_FRAME_FLAG_INTERLACED;
        const TOP_FIELD_FIRST = ffmsys::AV_FRAME_FLAG_TOP_FIELD_FIRST;
        const LOSSLESS = ffmsys::AV_FRAME_FLAG_LOSSLESS;
    }
}

bitflags! {
    pub struct DecodeErrorFlags: c_int {
        const INVALID_BITSTREAM = ffmsys::FF_DECODE_ERROR_INVALID_BITSTREAM;
        const MISSING_REFERENCE = ffmsys::FF_DECODE_ERROR_MISSING_REFERENCE;
        const CONCEALMENT_ACTIVE = ffmsys::FF_DECODE_ERROR_CONCEALMENT_ACTIVE;
        const DECODE_SLICES = ffmsys::FF_DECODE_ERROR_DECODE_SLICES;
    }
}

impl<K: Kind> Frame<K> {
    pub fn new() -> Result<Self, Error> {
        unsafe {
            let ptr = av_frame_alloc();
            Self::from_ptr(ptr).context(AllocateSnafu)
        }
    }

    pub fn try_clone(&self) -> Result<Self, Error> {
        unsafe {
            let ptr = av_frame_clone(self.ptr.as_ptr());
            Self::from_ptr(ptr).context(CloneSnafu)
        }
    }

    pub fn plane_buffer(&self, plane: c_int) -> Option<BufferRef> {
        unsafe {
            let ptr = av_frame_get_plane_buffer(self.as_ptr(), plane);
            BufferRef::ref_from_ptr(ptr).ok()
        }
    }

    pub fn side_data(&self, data_type: SideDataType) -> Option<SideData<'_>> {
        unsafe {
            let ptr = av_frame_get_side_data(self.as_ptr(), data_type.as_raw());
            SideData::from_ptr(ptr)
        }
    }

    pub fn pts(&self) -> Option<i64> {
        unsafe {
            match self.ptr.as_ref().pts {
                AV_NOPTS_VALUE => None,
                pts => Some(pts),
            }
        }
    }

    pub fn pkt_dts(&self) -> Option<i64> {
        unsafe {
            match self.ptr.as_ref().pkt_dts {
                AV_NOPTS_VALUE => None,
                dts => Some(dts),
            }
        }
    }

    pub fn time_base(&self) -> Rational {
        unsafe { self.ptr.as_ref().time_base }.into()
    }

    pub fn quality(&self) -> i32 {
        unsafe { self.ptr.as_ref().quality }
    }

    pub fn flags(&self) -> FrameFlags {
        FrameFlags::from_bits_retain(unsafe { self.ptr.as_ref().flags })
    }

    pub fn best_effort_timestamp(&self) -> Option<i64> {
        unsafe {
            match self.ptr.as_ref().best_effort_timestamp {
                AV_NOPTS_VALUE => None,
                timestamp => Some(timestamp),
            }
        }
    }

    pub fn metadata(&self) -> DictionaryRef<'_> {
        unsafe { DictionaryRef::from_ptr(self.ptr.as_ref().metadata, self) }
    }

    pub fn decode_error_flags(&self) -> DecodeErrorFlags {
        DecodeErrorFlags::from_bits_retain(unsafe { self.ptr.as_ref().decode_error_flags })
    }

    pub fn duration(&self) -> Option<i64> {
        let frame = unsafe { self.ptr.as_ref() };
        #[cfg(ffmpeg_6_0)]
        let duration = frame.duration;
        #[cfg(not(ffmpeg_6_0))]
        let duration = frame.pkt_duration;
        (duration > 0).then_some(duration)
    }

    pub fn clone_from(&mut self, source: &Frame<K>) -> Result<(), Error> {
        #[cfg(ffmpeg_6_1)]
        unsafe {
            let res = av_frame_replace(self.as_mut_ptr(), source.as_ptr());
            if res < 0 {
                return Err(res.into()).context(CloneFromSnafu);
            }
            Ok(())
        }

        #[cfg(not(ffmpeg_6_1))]
        unsafe {
            av_frame_unref(self.as_mut_ptr());
            let res = av_frame_ref(self.as_mut_ptr(), source.as_ptr());
            if res < 0 {
                return Err(res.into()).context(CloneFromSnafu);
            }
            Ok(())
        }
    }

    pub fn is_writable(&mut self) -> bool {
        unsafe { av_frame_is_writable(self.as_mut_ptr()) > 0 }
    }

    pub fn make_writable(&mut self) -> Result<(), Error> {
        unsafe {
            let res = av_frame_make_writable(self.as_mut_ptr());
            if res < 0 {
                return Err(res.into()).context(MakeWritableSnafu);
            }
            Ok(())
        }
    }

    pub fn copy_from(&mut self, source: &Frame<K>) -> Result<(), Error> {
        self.make_writable()?;
        unsafe {
            let res = av_frame_copy(self.as_mut_ptr(), source.as_ptr());
            if res < 0 {
                return Err(res.into()).context(CopySnafu);
            }
            Ok(())
        }
    }
}

impl<K: Kind> Frame<K> {
    pub unsafe fn from_ptr(ptr: *mut AVFrame) -> Option<Self> {
        let ptr = NonNull::new(ptr)?;
        Some(Self {
            ptr,
            _kind: PhantomData,
        })
    }

    pub fn as_ptr(&self) -> *const AVFrame {
        self.ptr.as_ptr()
    }

    pub fn as_mut_ptr(&mut self) -> *mut AVFrame {
        self.ptr.as_ptr()
    }
}

unsafe impl<K: Kind> Send for Frame<K> {}
unsafe impl<K: Kind> Sync for Frame<K> {}

impl<K: Kind> Clone for Frame<K> {
    fn clone(&self) -> Self {
        self.try_clone().expect("failed to clone frame")
    }
}

impl<K: Kind> Drop for Frame<K> {
    fn drop(&mut self) {
        let mut ptr = self.as_mut_ptr();
        unsafe {
            av_frame_free(&raw mut ptr);
        }
    }
}

impl SideData<'_> {
    pub unsafe fn from_ptr(ptr: *mut AVFrameSideData) -> Option<Self> {
        let ptr = NonNull::new(ptr)?;
        Some(Self {
            ptr,
            _frame: PhantomData,
        })
    }
}

impl SideDataType {
    pub fn name(&self) -> &str {
        unsafe {
            let ptr = av_frame_side_data_name(self.0);
            if ptr.is_null() {
                return "";
            }
            CStr::from_ptr(ptr).to_str().unwrap_or("")
        }
    }
}

impl SideDataType {
    pub fn from_raw(data_type: AVFrameSideDataType) -> Self {
        Self(data_type)
    }

    pub fn as_raw(self) -> AVFrameSideDataType {
        self.0
    }
}

impl fmt::Display for SideDataType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl Kind for Audio {}
impl Kind for Video {}

mod private {
    pub trait Sealed {}

    impl Sealed for super::Audio {}
    impl Sealed for super::Video {}
}
