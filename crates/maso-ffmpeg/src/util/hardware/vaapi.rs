// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::{ffi::c_void, marker::PhantomData, ptr::NonNull, slice};

use bitflags::bitflags;
use ffmsys::{AVVAAPIDeviceContext, AVVAAPIFramesContext};

use crate::util::{
    frame::{Error, Frame, MapFlags, Video, VideoData, VideoDataKind, map_frame, video_private},
    hardware::{FramesContext, Initialized, Uninitialized},
    pixel::PixelFormat,
};

pub struct Vaapi;

pub struct Device<'a, State = Initialized> {
    ptr: NonNull<AVVAAPIDeviceContext>,
    _owner: PhantomData<&'a ()>,
    _state: PhantomData<State>,
}

pub struct Frames<'a, State = Initialized> {
    ptr: NonNull<AVVAAPIFramesContext>,
    _owner: PhantomData<&'a ()>,
    _state: PhantomData<State>,
}

#[derive(Clone, Copy)]
pub struct Data<'a> {
    frame: &'a Frame<Video>,
    surface_id: u32,
}

#[derive(Clone, Copy)]
pub struct Display<'a> {
    ptr: NonNull<c_void>,
    _device: PhantomData<&'a ()>,
}

bitflags! {
    pub struct DriverQuirks: u32 {
        const USER_SET = 1 << 0;
        const RENDER_PARAM_BUFFERS = 1 << 1;
        const ATTRIB_MEMTYPE = 1 << 2;
        const SURFACE_ATTRIBUTES = 1 << 3;
    }
}

const VA_INVALID_ID: u32 = 0xffff_ffff;

impl<'a> VideoDataKind<'a> for Vaapi {
    type Output = Data<'a>;

    fn get(data: VideoData<'a>) -> Option<Self::Output> {
        if let VideoData::Vaapi(vaapi) = data {
            Some(vaapi)
        } else {
            None
        }
    }
}

impl super::private::Sealed for Vaapi {}
impl video_private::Sealed for Vaapi {}

impl<State> Device<'_, State> {
    pub fn display(&self) -> Option<Display<'_>> {
        let display = unsafe { self.ptr.as_ref().display };
        let ptr = NonNull::new(display)?;
        Some(Display {
            ptr,
            _device: PhantomData,
        })
    }

    pub fn driver_quirks(&self) -> DriverQuirks {
        let quirks = unsafe { self.ptr.as_ref().driver_quirks };
        DriverQuirks::from_bits_retain(quirks)
    }

    pub(super) unsafe fn from_raw(ptr: NonNull<c_void>) -> Self {
        Self {
            ptr: ptr.cast(),
            _owner: PhantomData,
            _state: PhantomData,
        }
    }
}

impl Device<'_, Uninitialized> {
    pub unsafe fn set_display(&mut self, display: *mut c_void) {
        unsafe { self.ptr.as_mut().display = display };
    }

    pub fn set_driver_quirks(&mut self, quirks: DriverQuirks) {
        unsafe { self.ptr.as_mut().driver_quirks = (quirks | DriverQuirks::USER_SET).bits() };
    }
}

impl<State> Frames<'_, State> {
    pub fn surface_ids(&self) -> &[u32] {
        unsafe {
            let ptr = self.ptr.as_ref();
            let surface_ids = ptr.surface_ids;
            let nb_surfaces = ptr.nb_surfaces;
            if surface_ids.is_null() || nb_surfaces <= 0 {
                return &[];
            }
            slice::from_raw_parts(surface_ids, nb_surfaces as usize)
        }
    }

    pub(super) unsafe fn from_raw(ptr: NonNull<c_void>) -> Self {
        Self {
            ptr: ptr.cast(),
            _owner: PhantomData,
            _state: PhantomData,
        }
    }
}

impl<'a> Data<'a> {
    pub(crate) fn new(frame: &'a Frame<Video>) -> Option<Self> {
        let surface_id = unsafe { (*frame.as_ptr()).data[3].addr() as u32 };
        if surface_id == VA_INVALID_ID {
            return None;
        }
        Some(Self { frame, surface_id })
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

    pub fn surface_id(&self) -> u32 {
        self.surface_id
    }
}

impl Display<'_> {
    pub fn as_ptr(&self) -> *mut c_void {
        self.ptr.as_ptr()
    }
}
