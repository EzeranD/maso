// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::{
    ffi::{CStr, CString},
    fmt, iter,
    ptr::{self, NonNull},
};

use ffmsys::{
    AVBufferRef, AVHWDeviceContext, AVHWDeviceType, av_hwdevice_ctx_create,
    av_hwdevice_find_type_by_name, av_hwdevice_get_type_name, av_hwdevice_iterate_types,
};
use snafu::{ResultExt, Snafu};

use super::private;
use crate::util::{
    Code,
    buffer::{self, BufferRef, Error::NullBuffer},
};

#[derive(Debug, Snafu)]
pub enum Error {
    #[snafu(display("failed to create device context"))]
    CreateDevice { source: Code },
    #[snafu(transparent)]
    Buffer { source: buffer::Error },
}

#[derive(Clone)]
pub struct DeviceContext {
    inner: BufferRef,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeviceType(AVHWDeviceType);

pub enum HwContext<'a> {
    Unknown,
    Vaapi(super::vaapi::Device<'a>),
    #[cfg(all(target_os = "windows", feature = "d3d11"))]
    D3d11(super::d3d11::Device<'a>),
    #[cfg(unix)]
    Drm(super::drm::Device<'a>),
    #[cfg(all(feature = "vulkan", ffmpeg_6_1))]
    Vulkan(super::vulkan::Device<'a>),
    #[cfg(all(target_os = "windows", feature = "d3d12", ffmpeg_7_0))]
    D3d12(super::d3d12::Device<'a>),
}

pub trait HwContextKind<'a>: private::Sealed {
    type Output;

    fn get(ctx: HwContext<'a>) -> Option<Self::Output>;
}

impl DeviceContext {
    pub fn new(device_type: DeviceType) -> Result<Self, Error> {
        let mut ptr = ptr::null_mut();
        let res = unsafe {
            av_hwdevice_ctx_create(
                &raw mut ptr,
                device_type.as_raw(),
                ptr::null(),
                ptr::null_mut(),
                0,
            )
        };
        if res < 0 {
            return Err(res.into()).context(CreateDeviceSnafu);
        }

        let inner = unsafe { BufferRef::from_ptr(ptr).ok_or(NullBuffer)? };
        if inner.data_ptr::<AVHWDeviceContext>().is_null() {
            return Err(NullBuffer.into());
        }

        Ok(Self { inner })
    }

    pub fn device_type(&self) -> DeviceType {
        DeviceType::from_raw(self.device().type_)
    }

    pub fn hwctx(&self) -> HwContext<'_> {
        let Some(hwctx) = NonNull::new(self.device().hwctx) else {
            return HwContext::Unknown;
        };
        unsafe {
            match self.device_type().as_raw() {
                AVHWDeviceType::AV_HWDEVICE_TYPE_VAAPI => {
                    HwContext::Vaapi(super::vaapi::Device::from_raw(hwctx))
                }
                #[cfg(all(target_os = "windows", feature = "d3d11"))]
                AVHWDeviceType::AV_HWDEVICE_TYPE_D3D11VA => {
                    HwContext::D3d11(super::d3d11::Device::from_raw(hwctx))
                }
                #[cfg(unix)]
                AVHWDeviceType::AV_HWDEVICE_TYPE_DRM => {
                    HwContext::Drm(super::drm::Device::from_raw(hwctx))
                }
                #[cfg(all(feature = "vulkan", ffmpeg_6_1))]
                AVHWDeviceType::AV_HWDEVICE_TYPE_VULKAN => {
                    HwContext::Vulkan(super::vulkan::Device::from_raw(hwctx))
                }
                #[cfg(all(target_os = "windows", feature = "d3d12", ffmpeg_7_0))]
                AVHWDeviceType::AV_HWDEVICE_TYPE_D3D12VA => {
                    HwContext::D3d12(super::d3d12::Device::from_raw(hwctx))
                }
                _ => HwContext::Unknown,
            }
        }
    }

    fn device(&self) -> &AVHWDeviceContext {
        unsafe { &*self.inner.data_ptr::<AVHWDeviceContext>() }
    }

    pub unsafe fn from_buffer(inner: BufferRef) -> Self {
        Self { inner }
    }

    pub unsafe fn from_ptr(ptr: *mut AVBufferRef) -> Option<Self> {
        let inner = unsafe { BufferRef::from_ptr(ptr)? };
        Some(Self { inner })
    }

    pub fn as_ptr(&self) -> *const AVBufferRef {
        self.inner.as_ptr()
    }

    pub fn as_mut_ptr(&mut self) -> *mut AVBufferRef {
        self.inner.as_mut_ptr()
    }

    pub fn into_ptr(self) -> *mut AVBufferRef {
        self.inner.into_ptr()
    }
}

impl DeviceType {
    pub fn iter() -> impl Iterator<Item = Self> {
        let mut prev = AVHWDeviceType::AV_HWDEVICE_TYPE_NONE;
        iter::from_fn(move || {
            let device = unsafe { av_hwdevice_iterate_types(prev) };
            if device == AVHWDeviceType::AV_HWDEVICE_TYPE_NONE {
                return None;
            }
            prev = device;
            Some(Self::from_raw(device))
        })
    }

    pub fn find_by_name(name: &str) -> Option<Self> {
        let name = CString::new(name).ok()?;
        let device = unsafe { av_hwdevice_find_type_by_name(name.as_ptr()) };
        if device == AVHWDeviceType::AV_HWDEVICE_TYPE_NONE {
            None
        } else {
            Some(Self::from_raw(device))
        }
    }

    pub fn name(&self) -> Option<&str> {
        unsafe {
            let ptr = av_hwdevice_get_type_name(self.0);
            if ptr.is_null() {
                return None;
            }
            CStr::from_ptr(ptr).to_str().ok()
        }
    }
}

impl DeviceType {
    pub fn from_raw(device_type: AVHWDeviceType) -> Self {
        Self(device_type)
    }

    pub fn as_raw(&self) -> AVHWDeviceType {
        self.0
    }
}

impl fmt::Display for DeviceType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name().unwrap_or("unknown"))
    }
}

impl<'a> HwContext<'a> {
    pub fn get<K: HwContextKind<'a>>(self) -> Option<K::Output> {
        K::get(self)
    }
}

impl<'a> HwContextKind<'a> for super::vaapi::Vaapi {
    type Output = super::vaapi::Device<'a>;

    fn get(ctx: HwContext<'a>) -> Option<Self::Output> {
        if let HwContext::Vaapi(vaapi) = ctx {
            Some(vaapi)
        } else {
            None
        }
    }
}

#[cfg(all(target_os = "windows", feature = "d3d11"))]
impl<'a> HwContextKind<'a> for super::d3d11::D3d11 {
    type Output = super::d3d11::Device<'a>;

    fn get(ctx: HwContext<'a>) -> Option<Self::Output> {
        if let HwContext::D3d11(d3d11) = ctx {
            Some(d3d11)
        } else {
            None
        }
    }
}

#[cfg(unix)]
impl<'a> HwContextKind<'a> for super::drm::Drm {
    type Output = super::drm::Device<'a>;

    fn get(ctx: HwContext<'a>) -> Option<Self::Output> {
        if let HwContext::Drm(drm) = ctx {
            Some(drm)
        } else {
            None
        }
    }
}

#[cfg(all(feature = "vulkan", ffmpeg_6_1))]
impl<'a> HwContextKind<'a> for super::vulkan::Vulkan {
    type Output = super::vulkan::Device<'a>;

    fn get(ctx: HwContext<'a>) -> Option<Self::Output> {
        if let HwContext::Vulkan(vulkan) = ctx {
            Some(vulkan)
        } else {
            None
        }
    }
}

#[cfg(all(target_os = "windows", feature = "d3d12", ffmpeg_7_0))]
impl<'a> HwContextKind<'a> for super::d3d12::D3d12 {
    type Output = super::d3d12::Device<'a>;

    fn get(ctx: HwContext<'a>) -> Option<Self::Output> {
        if let HwContext::D3d12(d3d12) = ctx {
            Some(d3d12)
        } else {
            None
        }
    }
}
