// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::{
    ffi::c_void,
    marker::PhantomData,
    os::fd::{BorrowedFd, FromRawFd, IntoRawFd, OwnedFd},
    ptr::NonNull,
    slice,
};

use ffmsys::{
    AVDRMDeviceContext, AVDRMFrameDescriptor, AVDRMLayerDescriptor, AVDRMObjectDescriptor,
    AVDRMPlaneDescriptor, AVHWDeviceContext,
};

use crate::util::{
    frame::{Error, Frame, MapFlags, Video, VideoData, VideoDataKind, map_frame, video_private},
    hardware::{FramesContext, Initialized, Uninitialized},
    pixel::PixelFormat,
};

pub struct Drm;

pub struct Device<'a, State = Initialized> {
    ptr: NonNull<AVDRMDeviceContext>,
    _owner: PhantomData<&'a ()>,
    _state: PhantomData<State>,
}

#[derive(Clone, Copy)]
pub struct Data<'a> {
    frame: &'a Frame<Video>,
    ptr: NonNull<AVDRMFrameDescriptor>,
}

pub struct Layer<'a> {
    inner: &'a AVDRMLayerDescriptor,
    objects: &'a [Object],
}

pub struct Plane<'a> {
    inner: &'a AVDRMPlaneDescriptor,
    objects: &'a [Object],
}

#[repr(transparent)]
pub struct Object(AVDRMObjectDescriptor);

pub(super) unsafe fn prepare(device: &mut AVHWDeviceContext) {
    let hwctx = unsafe { &mut *device.hwctx.cast::<AVDRMDeviceContext>() };
    hwctx.fd = -1;
    device.free = Some(free_device);
}

unsafe extern "C" fn free_device(device: *mut AVHWDeviceContext) {
    let hwctx = unsafe { &*(*device).hwctx.cast::<AVDRMDeviceContext>() };
    if hwctx.fd >= 0 {
        unsafe { drop(OwnedFd::from_raw_fd(hwctx.fd)) };
    }
}

impl<'a> VideoDataKind<'a> for Drm {
    type Output = Data<'a>;

    fn get(data: VideoData<'a>) -> Option<Self::Output> {
        if let VideoData::Drm(drm) = data {
            Some(drm)
        } else {
            None
        }
    }
}

impl super::private::Sealed for Drm {}
impl video_private::Sealed for Drm {}

impl<State> Device<'_, State> {
    pub fn fd(&self) -> Option<BorrowedFd<'_>> {
        unsafe {
            let fd = self.ptr.as_ref().fd;
            if fd < 0 {
                return None;
            }
            Some(BorrowedFd::borrow_raw(fd))
        }
    }
}

impl Device<'_, Uninitialized> {
    pub fn set_fd(&mut self, fd: OwnedFd) {
        let slot = unsafe { &mut self.ptr.as_mut().fd };
        let prev = std::mem::replace(slot, fd.into_raw_fd());
        if prev >= 0 {
            unsafe { drop(OwnedFd::from_raw_fd(prev)) };
        }
    }
}

impl<State> Device<'_, State> {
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
        let ptr: NonNull<AVDRMFrameDescriptor> =
            NonNull::new(unsafe { (*frame.as_ptr()).data[0] })?.cast();
        let desc = unsafe { ptr.as_ref() };

        let objects = desc.objects.get(..usize::try_from(desc.nb_objects).ok()?)?;
        let layers = desc.layers.get(..usize::try_from(desc.nb_layers).ok()?)?;
        for layer in layers {
            let planes = layer.planes.get(..usize::try_from(layer.nb_planes).ok()?)?;
            for plane in planes {
                objects.get(usize::try_from(plane.object_index).ok()?)?;
            }
        }

        Some(Self { frame, ptr })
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

    pub fn objects(&self) -> &'a [Object] {
        let ptr = unsafe { self.ptr.as_ref() };
        let len = ptr.nb_objects as usize;
        unsafe { slice::from_raw_parts(ptr.objects.as_ptr().cast(), len) }
    }

    pub fn layers(&self) -> impl ExactSizeIterator<Item = Layer<'a>> + use<'a> {
        let ptr = unsafe { self.ptr.as_ref() };
        let len = ptr.nb_layers as usize;
        let objects = self.objects();
        ptr.layers[..len]
            .iter()
            .map(move |inner| Layer { inner, objects })
    }

    pub fn as_ptr(&self) -> *const AVDRMFrameDescriptor {
        self.ptr.as_ptr()
    }
}

impl<'a> Layer<'a> {
    pub fn format(&self) -> u32 {
        self.inner.format
    }

    pub fn planes(&self) -> impl ExactSizeIterator<Item = Plane<'a>> + use<'a> {
        let len = self.inner.nb_planes as usize;
        let objects = self.objects;
        self.inner.planes[..len]
            .iter()
            .map(move |inner| Plane { inner, objects })
    }
}

impl<'a> Plane<'a> {
    pub fn object_index(&self) -> usize {
        self.inner.object_index as usize
    }

    pub fn object(&self) -> &'a Object {
        &self.objects[self.object_index()]
    }

    pub fn offset(&self) -> isize {
        self.inner.offset
    }

    pub fn pitch(&self) -> isize {
        self.inner.pitch
    }
}

impl Object {
    pub fn fd(&self) -> Option<BorrowedFd<'_>> {
        let fd = self.0.fd;
        if fd < 0 {
            return None;
        }
        Some(unsafe { BorrowedFd::borrow_raw(fd) })
    }

    pub fn size(&self) -> usize {
        self.0.size
    }

    pub fn format_modifier(&self) -> u64 {
        self.0.format_modifier
    }
}
