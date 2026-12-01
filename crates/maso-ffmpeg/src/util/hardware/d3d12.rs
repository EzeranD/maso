// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::{ffi::c_void, marker::PhantomData, os::windows::io::BorrowedHandle, ptr::NonNull};

#[cfg(ffmpeg_8_1)]
use bitflags::bitflags;
#[cfg(ffmpeg_8_1)]
use ffmsys::AVD3D12VAFrameFlags;
use ffmsys::{AVD3D12VADeviceContext, AVD3D12VAFrame, AVD3D12VAFramesContext, AVHWDeviceContext};
#[cfg(ffmpeg_8_1)]
use windows::Win32::Graphics::Direct3D12::D3D12_HEAP_FLAGS;
#[cfg(ffmpeg_7_1)]
use windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_FLAGS;
use windows::{
    Win32::{
        Foundation::HANDLE,
        Graphics::{
            Direct3D12::{ID3D12Device, ID3D12Fence, ID3D12Resource},
            Dxgi::Common::DXGI_FORMAT,
        },
        Media::MediaFoundation::ID3D12VideoDevice,
    },
    core::Interface,
};

use crate::util::{
    frame::{Error, Frame, MapFlags, Video, VideoData, VideoDataKind, map_frame, video_private},
    hardware::{FramesContext, Initialized, Uninitialized},
    pixel::PixelFormat,
};

pub struct D3d12;

pub struct Device<'a, State = Initialized> {
    ptr: NonNull<AVD3D12VADeviceContext>,
    _owner: PhantomData<&'a ()>,
    _state: PhantomData<State>,
}

pub struct Frames<'a, State = Initialized> {
    ptr: NonNull<AVD3D12VAFramesContext>,
    _owner: PhantomData<&'a ()>,
    _state: PhantomData<State>,
}

#[derive(Clone, Copy)]
pub struct Data<'a> {
    frame: &'a Frame<Video>,
    ptr: NonNull<AVD3D12VAFrame>,
}

#[cfg(ffmpeg_8_1)]
bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct FrameFlags: u32 {
        const NONE = AVD3D12VAFrameFlags::AV_D3D12VA_FRAME_FLAG_NONE as u32;
        const TEXTURE_ARRAY = AVD3D12VAFrameFlags::AV_D3D12VA_FRAME_FLAG_TEXTURE_ARRAY as u32;
    }
}

pub(super) unsafe fn prepare(device: &mut AVHWDeviceContext) {
    device.free = Some(free_device);
}

unsafe extern "C" fn free_device(device: *mut AVHWDeviceContext) {
    let hwctx = unsafe { &mut *(*device).hwctx.cast::<AVD3D12VADeviceContext>() };
    if !hwctx.device.is_null() {
        unsafe { drop(ID3D12Device::from_raw(hwctx.device.cast())) };
    }
}

impl<'a> VideoDataKind<'a> for D3d12 {
    type Output = Data<'a>;

    fn get(data: VideoData<'a>) -> Option<Self::Output> {
        if let VideoData::D3d12(d3d12) = data {
            Some(d3d12)
        } else {
            None
        }
    }
}

impl super::private::Sealed for D3d12 {}
impl video_private::Sealed for D3d12 {}

impl<State> Device<'_, State> {
    pub fn device(&self) -> Option<&ID3D12Device> {
        unsafe {
            let raw = (&raw const self.ptr.as_ref().device).cast();
            ID3D12Device::from_raw_borrowed(&*raw)
        }
    }

    pub fn video_device(&self) -> Option<&ID3D12VideoDevice> {
        unsafe {
            let raw = (&raw const self.ptr.as_ref().video_device).cast();
            ID3D12VideoDevice::from_raw_borrowed(&*raw)
        }
    }

    #[cfg(ffmpeg_8_1)]
    pub fn resource_flags(&self) -> D3D12_RESOURCE_FLAGS {
        let raw = unsafe { self.ptr.as_ref().resource_flags };
        D3D12_RESOURCE_FLAGS(raw as i32)
    }

    #[cfg(ffmpeg_8_1)]
    pub fn heap_flags(&self) -> D3D12_HEAP_FLAGS {
        let raw = unsafe { self.ptr.as_ref().heap_flags };
        D3D12_HEAP_FLAGS(raw as i32)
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
    pub fn set_device(&mut self, device: ID3D12Device) {
        let slot = unsafe { &mut self.ptr.as_mut().device };
        let prev = std::mem::replace(slot, device.into_raw().cast());
        if !prev.is_null() {
            unsafe { drop(ID3D12Device::from_raw(prev.cast())) };
        }
    }

    #[cfg(ffmpeg_8_1)]
    pub fn set_resource_flags(&mut self, flags: D3D12_RESOURCE_FLAGS) {
        unsafe { self.ptr.as_mut().resource_flags = flags.0 as u32 };
    }

    #[cfg(ffmpeg_8_1)]
    pub fn set_heap_flags(&mut self, flags: D3D12_HEAP_FLAGS) {
        unsafe { self.ptr.as_mut().heap_flags = flags.0 as u32 };
    }
}

impl<State> Frames<'_, State> {
    pub fn format(&self) -> DXGI_FORMAT {
        let format = unsafe { self.ptr.as_ref().format };
        DXGI_FORMAT(format)
    }

    #[cfg(ffmpeg_7_1)]
    pub fn resource_flags(&self) -> D3D12_RESOURCE_FLAGS {
        #[cfg(ffmpeg_8_1)]
        let raw = unsafe { self.ptr.as_ref().resource_flags };
        #[cfg(not(ffmpeg_8_1))]
        let raw = unsafe { self.ptr.as_ref().flags };
        D3D12_RESOURCE_FLAGS(raw as i32)
    }

    #[cfg(ffmpeg_8_1)]
    pub fn heap_flags(&self) -> D3D12_HEAP_FLAGS {
        let raw = unsafe { self.ptr.as_ref().heap_flags };
        D3D12_HEAP_FLAGS(raw as i32)
    }

    #[cfg(ffmpeg_8_1)]
    pub fn texture_array(&self) -> Option<&ID3D12Resource> {
        unsafe {
            let raw = (&raw const self.ptr.as_ref().texture_array).cast::<*mut c_void>();
            ID3D12Resource::from_raw_borrowed(&*raw)
        }
    }

    #[cfg(ffmpeg_8_1)]
    pub fn flags(&self) -> FrameFlags {
        let flags = unsafe { (&raw const self.ptr.as_ref().flags).cast::<u32>().read() };
        FrameFlags::from_bits_retain(flags)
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
    pub fn set_format(&mut self, format: DXGI_FORMAT) {
        unsafe { self.ptr.as_mut().format = format.0 };
    }

    #[cfg(ffmpeg_7_1)]
    pub fn set_resource_flags(&mut self, flags: D3D12_RESOURCE_FLAGS) {
        #[cfg(ffmpeg_8_1)]
        unsafe {
            self.ptr.as_mut().resource_flags = flags.0 as u32;
        }
        #[cfg(not(ffmpeg_8_1))]
        unsafe {
            self.ptr.as_mut().flags = flags.0 as u32;
        }
    }

    #[cfg(ffmpeg_8_1)]
    pub fn set_heap_flags(&mut self, flags: D3D12_HEAP_FLAGS) {
        unsafe { self.ptr.as_mut().heap_flags = flags.0 as u32 };
    }

    #[cfg(ffmpeg_8_1)]
    pub fn set_flags(&mut self, flags: FrameFlags) {
        unsafe {
            (&raw mut self.ptr.as_mut().flags)
                .cast::<u32>()
                .write(flags.bits());
        }
    }
}

impl<'a> Data<'a> {
    pub(crate) fn new(frame: &'a Frame<Video>) -> Option<Self> {
        let ptr = NonNull::new(unsafe { (*frame.as_ptr()).data[0] })?.cast();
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

    pub fn texture(&self) -> Option<&ID3D12Resource> {
        unsafe {
            let raw = (&raw const self.ptr.as_ref().texture).cast();
            ID3D12Resource::from_raw_borrowed(&*raw)
        }
    }

    pub fn subresource_index(&self) -> i32 {
        #[cfg(ffmpeg_8_1)]
        unsafe {
            self.ptr.as_ref().subresource_index
        }
        #[cfg(not(ffmpeg_8_1))]
        {
            0
        }
    }

    pub fn fence(&self) -> Option<&ID3D12Fence> {
        unsafe {
            let raw = (&raw const self.ptr.as_ref().sync_ctx.fence).cast();
            ID3D12Fence::from_raw_borrowed(&*raw)
        }
    }

    pub fn event(&self) -> Option<BorrowedHandle<'a>> {
        let handle = HANDLE(unsafe { self.ptr.as_ref().sync_ctx.event }.cast());
        if handle.is_invalid() {
            return None;
        }
        Some(unsafe { BorrowedHandle::borrow_raw(handle.0) })
    }

    pub unsafe fn fence_value(&self) -> u64 {
        unsafe { self.ptr.as_ref().sync_ctx.fence_value }
    }

    #[cfg(ffmpeg_8_1)]
    pub fn flags(&self) -> FrameFlags {
        let flags = unsafe { (&raw const self.ptr.as_ref().flags).cast::<u32>().read() };
        FrameFlags::from_bits_retain(flags)
    }
}
