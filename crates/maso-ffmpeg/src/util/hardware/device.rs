// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::{
    ffi::{CStr, CString},
    fmt, iter,
    marker::PhantomData,
    ptr::{self, NonNull},
};

use ffmsys::{
    AVBufferRef, AVHWDeviceContext, AVHWDeviceType, av_hwdevice_ctx_alloc, av_hwdevice_ctx_create,
    av_hwdevice_ctx_init, av_hwdevice_find_type_by_name, av_hwdevice_get_type_name,
    av_hwdevice_iterate_types,
};
use snafu::{ResultExt, Snafu, ensure};

use super::{Initialized, Uninitialized, private};
use crate::util::{
    Code,
    buffer::{self, BufferRef, Error::NullBuffer},
};

#[derive(Debug, Snafu)]
pub enum Error {
    #[snafu(display("failed to create device context"))]
    CreateDevice { source: Code },
    #[snafu(display("failed to initialize device context"))]
    Init { source: Code },
    #[snafu(display("manual initialization is unsupported for {device_type}"))]
    UnsupportedInitialization { device_type: DeviceType },
    #[snafu(display("missing required device configuration for {device_type}"))]
    MissingConfiguration { device_type: DeviceType },
    #[snafu(transparent)]
    Buffer { source: buffer::Error },
}

pub struct DeviceContext<State = Initialized> {
    inner: BufferRef,
    _state: PhantomData<State>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeviceType(AVHWDeviceType);

pub enum HwContext<'a, State = Initialized> {
    Unknown,
    Vaapi(super::vaapi::Device<'a, State>),
    #[cfg(all(target_os = "windows", feature = "d3d11"))]
    D3d11(super::d3d11::Device<'a, State>),
    #[cfg(unix)]
    Drm(super::drm::Device<'a, State>),
    #[cfg(feature = "vulkan")]
    Vulkan(super::vulkan::Device<'a, State>),
    #[cfg(all(target_os = "windows", feature = "d3d12", ffmpeg_7_0))]
    D3d12(super::d3d12::Device<'a, State>),
}

pub trait HwContextKind<'a, State = Initialized>: private::Sealed {
    type Output;

    fn get(ctx: HwContext<'a, State>) -> Option<Self::Output>;
}

impl DeviceContext<Uninitialized> {
    pub fn alloc(device_type: DeviceType) -> Result<Self, Error> {
        let ptr = unsafe { av_hwdevice_ctx_alloc(device_type.as_raw()) };
        let inner = unsafe { BufferRef::from_ptr(ptr).ok_or(NullBuffer)? };
        let context = Self::from_inner(inner)?;

        let device = unsafe { &mut *context.inner.data_ptr::<AVHWDeviceContext>().cast_mut() };
        match device.type_ {
            #[cfg(unix)]
            AVHWDeviceType::AV_HWDEVICE_TYPE_DRM => unsafe { super::drm::prepare(device) },
            #[cfg(all(target_os = "windows", feature = "d3d12", ffmpeg_7_0))]
            AVHWDeviceType::AV_HWDEVICE_TYPE_D3D12VA => unsafe { super::d3d12::prepare(device) },
            #[cfg(feature = "vulkan")]
            AVHWDeviceType::AV_HWDEVICE_TYPE_VULKAN => unsafe { super::vulkan::prepare(device) },
            _ => {}
        }

        Ok(context)
    }

    pub fn init(mut self) -> Result<DeviceContext<Initialized>, Error> {
        let device_type = self.device_type();
        let configured = match self.hwctx_mut() {
            HwContext::Vaapi(device) => device.display().is_some(),
            #[cfg(all(target_os = "windows", feature = "d3d11"))]
            HwContext::D3d11(device) => device.device().is_some(),
            #[cfg(all(target_os = "windows", feature = "d3d12", ffmpeg_7_0))]
            HwContext::D3d12(device) => device.device().is_some(),
            #[cfg(unix)]
            HwContext::Drm(_) => true,
            #[cfg(all(feature = "vulkan", not(ffmpeg_5_0)))]
            HwContext::Vulkan(mut device) => {
                device.resolve_shared_queues();
                device.is_configured()
            }
            #[cfg(all(feature = "vulkan", ffmpeg_5_0))]
            HwContext::Vulkan(device) => device.is_configured(),
            _ => return UnsupportedInitializationSnafu { device_type }.fail(),
        };
        ensure!(configured, MissingConfigurationSnafu { device_type });

        let res = unsafe { av_hwdevice_ctx_init(self.inner.as_mut_ptr()) };
        if res < 0 {
            return Err(res.into()).context(InitSnafu);
        }
        Ok(DeviceContext {
            inner: self.inner,
            _state: PhantomData,
        })
    }
    pub fn hwctx_mut(&mut self) -> HwContext<'_, Uninitialized> {
        self.hwctx_inner()
    }
}

impl DeviceContext<Initialized> {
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
        Self::from_inner(inner)
    }

    pub fn hwctx(&self) -> HwContext<'_> {
        self.hwctx_inner()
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

impl<State> DeviceContext<State> {
    pub fn device_type(&self) -> DeviceType {
        DeviceType::from_raw(self.device().type_)
    }

    pub unsafe fn from_ptr(ptr: *mut AVBufferRef) -> Option<Self> {
        let inner = unsafe { BufferRef::from_ptr(ptr)? };
        Self::from_inner(inner).ok()
    }

    pub unsafe fn ref_from_ptr(ptr: *mut AVBufferRef) -> Option<Self> {
        let inner = unsafe { BufferRef::ref_from_ptr(ptr).ok()? };
        Self::from_inner(inner).ok()
    }

    fn from_inner(inner: BufferRef) -> Result<Self, Error> {
        if inner.data_ptr::<AVHWDeviceContext>().is_null() {
            return Err(NullBuffer.into());
        }
        Ok(Self {
            inner,
            _state: PhantomData,
        })
    }

    fn hwctx_inner(&self) -> HwContext<'_, State> {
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
                #[cfg(feature = "vulkan")]
                AVHWDeviceType::AV_HWDEVICE_TYPE_VULKAN => {
                    HwContext::Vulkan(super::vulkan::Device::from_raw(
                        hwctx,
                        self.device()
                            .user_opaque
                            .cast::<super::vulkan::Extensions>(),
                    ))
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
}

impl Clone for DeviceContext<Initialized> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            _state: PhantomData,
        }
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

impl<'a, State> HwContext<'a, State> {
    pub fn get<K: HwContextKind<'a, State>>(self) -> Option<K::Output> {
        K::get(self)
    }
}

impl<'a, State> HwContextKind<'a, State> for super::vaapi::Vaapi {
    type Output = super::vaapi::Device<'a, State>;

    fn get(ctx: HwContext<'a, State>) -> Option<Self::Output> {
        if let HwContext::Vaapi(vaapi) = ctx {
            Some(vaapi)
        } else {
            None
        }
    }
}

#[cfg(all(target_os = "windows", feature = "d3d11"))]
impl<'a, State> HwContextKind<'a, State> for super::d3d11::D3d11 {
    type Output = super::d3d11::Device<'a, State>;

    fn get(ctx: HwContext<'a, State>) -> Option<Self::Output> {
        if let HwContext::D3d11(d3d11) = ctx {
            Some(d3d11)
        } else {
            None
        }
    }
}

#[cfg(unix)]
impl<'a, State> HwContextKind<'a, State> for super::drm::Drm {
    type Output = super::drm::Device<'a, State>;

    fn get(ctx: HwContext<'a, State>) -> Option<Self::Output> {
        if let HwContext::Drm(drm) = ctx {
            Some(drm)
        } else {
            None
        }
    }
}

#[cfg(feature = "vulkan")]
impl<'a, State> HwContextKind<'a, State> for super::vulkan::Vulkan {
    type Output = super::vulkan::Device<'a, State>;

    fn get(ctx: HwContext<'a, State>) -> Option<Self::Output> {
        if let HwContext::Vulkan(vulkan) = ctx {
            Some(vulkan)
        } else {
            None
        }
    }
}

#[cfg(all(target_os = "windows", feature = "d3d12", ffmpeg_7_0))]
impl<'a, State> HwContextKind<'a, State> for super::d3d12::D3d12 {
    type Output = super::d3d12::Device<'a, State>;

    fn get(ctx: HwContext<'a, State>) -> Option<Self::Output> {
        if let HwContext::D3d12(d3d12) = ctx {
            Some(d3d12)
        } else {
            None
        }
    }
}
