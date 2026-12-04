// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::{ffi::c_void, marker::PhantomData, ptr::NonNull};

#[cfg(ffmpeg_7_0)]
use ffmsys::AVVTFramesContext;

#[cfg(ffmpeg_7_0)]
use crate::util::{color::ColorRange, hardware::Uninitialized};
use crate::util::{
    frame::{Error, Frame, MapFlags, Video, VideoData, VideoDataKind, map_frame, video_private},
    hardware::{FramesContext, Initialized},
    pixel::PixelFormat,
};

pub struct VideoToolbox;

#[cfg(ffmpeg_7_0)]
pub struct Frames<'a, State = Initialized> {
    ptr: NonNull<AVVTFramesContext>,
    _owner: PhantomData<&'a ()>,
    _state: PhantomData<State>,
}

#[derive(Clone, Copy)]
pub struct Data<'a> {
    frame: &'a Frame<Video>,
    pixel_buffer: NonNull<c_void>,
}

#[derive(Clone, Copy)]
pub struct PixelBuffer<'a> {
    ptr: NonNull<c_void>,
    _frame: PhantomData<&'a Frame<Video>>,
}

impl<'a> VideoDataKind<'a> for VideoToolbox {
    type Output = Data<'a>;

    fn get(data: VideoData<'a>) -> Option<Self::Output> {
        if let VideoData::VideoToolbox(videotoolbox) = data {
            Some(videotoolbox)
        } else {
            None
        }
    }
}

impl super::private::Sealed for VideoToolbox {}
impl video_private::Sealed for VideoToolbox {}

#[cfg(ffmpeg_7_0)]
impl<State> Frames<'_, State> {
    pub fn color_range(&self) -> ColorRange {
        unsafe { self.ptr.as_ref().color_range }.into()
    }

    pub(super) unsafe fn from_raw(ptr: NonNull<c_void>) -> Self {
        Self {
            ptr: ptr.cast(),
            _owner: PhantomData,
            _state: PhantomData,
        }
    }
}

#[cfg(ffmpeg_7_0)]
impl Frames<'_, Uninitialized> {
    pub fn set_color_range(&mut self, range: ColorRange) {
        unsafe { self.ptr.as_mut().color_range = range.into() };
    }
}

impl<'a> Data<'a> {
    pub(crate) fn new(frame: &'a Frame<Video>) -> Option<Self> {
        let pixel_buffer = NonNull::new(unsafe { (*frame.as_ptr()).data[3] })?.cast();
        Some(Self {
            frame,
            pixel_buffer,
        })
    }

    pub fn frames_ctx(&self) -> Option<FramesContext<Initialized>> {
        unsafe { FramesContext::ref_from_ptr((*self.frame.as_ptr()).hw_frames_ctx) }
    }

    pub fn sw_format(&self) -> Option<PixelFormat> {
        Some(self.frames_ctx()?.sw_format())
    }

    pub fn map(&self, format: Option<PixelFormat>, flags: MapFlags) -> Result<Frame<Video>, Error> {
        map_frame(self.frame, format, flags)
    }

    pub fn pixel_buffer(&self) -> PixelBuffer<'a> {
        PixelBuffer {
            ptr: self.pixel_buffer,
            _frame: PhantomData,
        }
    }
}

impl PixelBuffer<'_> {
    pub fn as_ptr(&self) -> *mut c_void {
        self.ptr.as_ptr()
    }
}
