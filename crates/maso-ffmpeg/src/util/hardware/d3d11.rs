// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::{ffi::c_void, marker::PhantomData, ptr::NonNull};

use ffmsys::{AVD3D11VADeviceContext, AVD3D11VAFramesContext};
use windows::{
    Win32::Graphics::Direct3D11::{
        D3D11_BIND_FLAG, D3D11_RESOURCE_MISC_FLAG, ID3D11Device, ID3D11DeviceContext,
        ID3D11Texture2D, ID3D11VideoContext, ID3D11VideoDevice,
    },
    core::Interface,
};

use crate::util::{
    frame::{Error, Frame, MapFlags, Video, VideoData, VideoDataKind, map_frame, video_private},
    hardware::{FramesContext, Initialized, Uninitialized},
    pixel::PixelFormat,
};

pub struct D3d11;

pub struct Device<'a, State = Initialized> {
    ptr: NonNull<AVD3D11VADeviceContext>,
    _owner: PhantomData<&'a ()>,
    _state: PhantomData<State>,
}

pub struct Frames<'a, State = Initialized> {
    ptr: NonNull<AVD3D11VAFramesContext>,
    _owner: PhantomData<&'a ()>,
    _state: PhantomData<State>,
}

#[derive(Clone, Copy)]
pub struct Data<'a> {
    frame: &'a Frame<Video>,
    texture: *mut c_void,
    array_index: u32,
}

pub struct LockedDevice<'a> {
    lock_ctx: *mut c_void,
    unlock: unsafe extern "C" fn(*mut c_void),
    _owner: PhantomData<&'a ()>,
}

impl<'a> VideoDataKind<'a> for D3d11 {
    type Output = Data<'a>;

    fn get(data: VideoData<'a>) -> Option<Self::Output> {
        if let VideoData::D3d11(d3d11) = data {
            Some(d3d11)
        } else {
            None
        }
    }
}

impl super::private::Sealed for D3d11 {}
impl video_private::Sealed for D3d11 {}

impl<'a, State> Device<'a, State> {
    pub fn device(&self) -> Option<&ID3D11Device> {
        unsafe {
            let raw = (&raw const self.ptr.as_ref().device).cast();
            ID3D11Device::from_raw_borrowed(&*raw)
        }
    }

    pub fn device_context(&self) -> Option<&ID3D11DeviceContext> {
        unsafe {
            let raw = (&raw const self.ptr.as_ref().device_context).cast();
            ID3D11DeviceContext::from_raw_borrowed(&*raw)
        }
    }

    pub fn video_device(&self) -> Option<&ID3D11VideoDevice> {
        unsafe {
            let raw = (&raw const self.ptr.as_ref().video_device).cast();
            ID3D11VideoDevice::from_raw_borrowed(&*raw)
        }
    }

    pub fn video_context(&self) -> Option<&ID3D11VideoContext> {
        unsafe {
            let raw = (&raw const self.ptr.as_ref().video_context).cast();
            ID3D11VideoContext::from_raw_borrowed(&*raw)
        }
    }

    pub fn lock(&self) -> Option<LockedDevice<'a>> {
        let dev = unsafe { self.ptr.as_ref() };
        let lock = dev.lock?;
        let unlock = dev.unlock?;
        let lock_ctx = dev.lock_ctx;
        unsafe { lock(lock_ctx) };

        Some(LockedDevice {
            lock_ctx,
            unlock,
            _owner: PhantomData,
        })
    }

    #[cfg(ffmpeg_8_1)]
    pub fn bind_flags(&self) -> D3D11_BIND_FLAG {
        let raw = unsafe { self.ptr.as_ref().BindFlags };
        D3D11_BIND_FLAG(raw as i32)
    }

    #[cfg(ffmpeg_8_1)]
    pub fn misc_flags(&self) -> D3D11_RESOURCE_MISC_FLAG {
        let raw = unsafe { self.ptr.as_ref().MiscFlags };
        D3D11_RESOURCE_MISC_FLAG(raw as i32)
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
    pub fn set_device(&mut self, device: ID3D11Device) {
        let slot = unsafe { &mut self.ptr.as_mut().device };
        let prev = std::mem::replace(slot, device.into_raw().cast());
        if !prev.is_null() {
            unsafe { drop(ID3D11Device::from_raw(prev.cast())) };
        }
    }

    #[cfg(ffmpeg_8_1)]
    pub fn set_bind_flags(&mut self, flags: D3D11_BIND_FLAG) {
        unsafe { self.ptr.as_mut().BindFlags = flags.0 as u32 };
    }

    #[cfg(ffmpeg_8_1)]
    pub fn set_misc_flags(&mut self, flags: D3D11_RESOURCE_MISC_FLAG) {
        unsafe { self.ptr.as_mut().MiscFlags = flags.0 as u32 };
    }
}

impl<State> Frames<'_, State> {
    pub fn texture(&self) -> Option<&ID3D11Texture2D> {
        unsafe {
            let raw = (&raw const self.ptr.as_ref().texture).cast();
            ID3D11Texture2D::from_raw_borrowed(&*raw)
        }
    }

    pub fn bind_flags(&self) -> D3D11_BIND_FLAG {
        let raw = unsafe { self.ptr.as_ref().BindFlags };
        D3D11_BIND_FLAG(raw as i32)
    }

    pub fn misc_flags(&self) -> D3D11_RESOURCE_MISC_FLAG {
        let raw = unsafe { self.ptr.as_ref().MiscFlags };
        D3D11_RESOURCE_MISC_FLAG(raw as i32)
    }

    pub(super) unsafe fn from_raw(ptr: NonNull<c_void>) -> Self {
        Self {
            ptr: ptr.cast(),
            _owner: PhantomData,
            _state: PhantomData,
        }
    }
}

impl Frames<'_, Uninitialized> {
    pub fn set_texture(&mut self, texture: ID3D11Texture2D) {
        let slot = unsafe { &mut self.ptr.as_mut().texture };
        let prev = std::mem::replace(slot, texture.into_raw().cast());
        if !prev.is_null() {
            unsafe { drop(ID3D11Texture2D::from_raw(prev.cast())) };
        }
    }

    pub fn set_bind_flags(&mut self, flags: D3D11_BIND_FLAG) {
        unsafe { self.ptr.as_mut().BindFlags = flags.0 as u32 };
    }

    pub fn set_misc_flags(&mut self, flags: D3D11_RESOURCE_MISC_FLAG) {
        unsafe { self.ptr.as_mut().MiscFlags = flags.0 as u32 };
    }
}

impl<'a> Data<'a> {
    pub(crate) fn new(frame: &'a Frame<Video>) -> Option<Self> {
        let data = unsafe { (*frame.as_ptr()).data };
        let texture = NonNull::new(data[0])?.cast().as_ptr();
        let array_index = u32::try_from(data[1].addr()).ok()?;
        Some(Self {
            frame,
            texture,
            array_index,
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

    pub fn texture(&self) -> Option<&ID3D11Texture2D> {
        unsafe { ID3D11Texture2D::from_raw_borrowed(&self.texture) }
    }

    pub fn array_index(&self) -> u32 {
        self.array_index
    }
}

impl Drop for LockedDevice<'_> {
    fn drop(&mut self) {
        unsafe { (self.unlock)(self.lock_ctx) };
    }
}
