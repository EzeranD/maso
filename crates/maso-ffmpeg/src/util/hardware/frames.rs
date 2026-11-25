// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::{
    marker::PhantomData,
    ptr::{self, NonNull},
};

use error::{DeviceMismatchSnafu, InitSnafu, MissingDeviceSnafu, NoConfigSnafu, NotOfferedSnafu};
use ffmsys::{
    AVBufferRef, AVHWDeviceType, AVHWFramesContext, av_hwframe_ctx_init,
    avcodec_get_hw_frames_parameters,
};
use snafu::{OptionExt, ResultExt, Snafu, ensure};

use super::{DeviceContext, private};
use crate::{
    codec::{
        context::GetFormatContext,
        hw_config::{HwConfig, Methods},
    },
    util::{
        Code,
        buffer::{self, BufferRef, Error::NullBuffer},
        pixel::PixelFormat,
    },
};

#[derive(Debug, Snafu)]
#[snafu(module)]
pub enum Error {
    #[snafu(display("format is not offered by the decoder"))]
    NotOffered,
    #[snafu(display("no hardware device is available"))]
    MissingDevice,
    #[snafu(display("no hardware configuration is available for the format"))]
    NoConfig,
    #[snafu(display("device type does not match the format's hardware configuration"))]
    DeviceMismatch,
    #[snafu(transparent)]
    Buffer { source: buffer::Error },
    #[snafu(display("failed to get hardware frames parameters"))]
    GetParameters { source: Code },
    #[snafu(display("failed to initialize hardware frames context"))]
    Init { source: Code },
}

#[derive(Clone)]
pub struct FramesContext<State = Uninitialized> {
    inner: BufferRef,
    _state: PhantomData<State>,
}

pub struct Uninitialized;

#[derive(Clone)]
pub struct Initialized;

pub enum HwContext<'a, State = Initialized> {
    Unknown,
    Vaapi(super::vaapi::Frames<'a, State>),
    #[cfg(all(target_vendor = "apple", feature = "videotoolbox", ffmpeg_7_0))]
    VideoToolbox(super::videotoolbox::Frames<'a, State>),
    #[cfg(all(target_os = "windows", feature = "d3d11"))]
    D3d11(super::d3d11::Frames<'a, State>),
    #[cfg(all(feature = "vulkan", ffmpeg_6_1))]
    Vulkan(super::vulkan::Frames<'a, State>),
    #[cfg(all(target_os = "windows", feature = "d3d12", ffmpeg_7_0))]
    D3d12(super::d3d12::Frames<'a, State>),
}

pub trait HwContextKind<'a, State = Initialized>: private::Sealed {
    type Output;

    fn get(ctx: HwContext<'a, State>) -> Option<Self::Output>;
}

impl FramesContext<Uninitialized> {
    pub fn new(
        context: &mut GetFormatContext<'_>,
        format: PixelFormat,
        device: Option<DeviceContext>,
    ) -> Result<Self, Error> {
        ensure!(context.formats().contains(&format), NotOfferedSnafu);

        let mut dev_ctx = device
            .or_else(|| context.device_ctx())
            .context(MissingDeviceSnafu)?;

        let codec = context.codec().context(NoConfigSnafu)?;
        let config = HwConfig::from_codec(codec)
            .find(|config| config.format() == format)
            .filter(|config| config.methods().contains(Methods::HW_FRAMES_CTX))
            .context(NoConfigSnafu)?;

        ensure!(
            config.device_type() == dev_ctx.device_type(),
            DeviceMismatchSnafu
        );

        let mut ptr = ptr::null_mut();
        let res = unsafe {
            avcodec_get_hw_frames_parameters(
                context.as_mut_ptr(),
                dev_ctx.as_mut_ptr(),
                format.as_raw(),
                &raw mut ptr,
            )
        };
        if res < 0 {
            return Err(Error::GetParameters {
                source: Code::from(res),
            });
        }

        let inner = unsafe { BufferRef::from_ptr(ptr).ok_or(NullBuffer)? };
        if inner.data_ptr::<AVHWFramesContext>().is_null() {
            return Err(NullBuffer.into());
        }

        Ok(Self {
            inner,
            _state: PhantomData,
        })
    }

    pub fn init(mut self) -> Result<FramesContext<Initialized>, Error> {
        let res = unsafe { av_hwframe_ctx_init(self.as_mut_ptr()) };
        if res < 0 {
            return Err(res.into()).context(InitSnafu);
        }
        Ok(FramesContext {
            inner: self.inner,
            _state: PhantomData,
        })
    }

    pub fn hwctx_mut(&mut self) -> HwContext<'_, Uninitialized> {
        self.hwctx_as::<Uninitialized>()
    }

    pub fn set_initial_pool_size(&mut self, size: usize) {
        let frames = unsafe { &mut *self.inner.data_ptr::<AVHWFramesContext>().cast_mut() };
        frames.initial_pool_size = size.min(i32::MAX as usize) as i32;
    }
}

impl FramesContext<Initialized> {
    pub unsafe fn ref_from_ptr(ptr: *mut AVBufferRef) -> Option<Self> {
        let inner = unsafe { BufferRef::ref_from_ptr(ptr).ok()? };
        if inner.data_ptr::<AVHWFramesContext>().is_null() {
            return None;
        }
        Some(Self {
            inner,
            _state: PhantomData,
        })
    }
}

impl<State> FramesContext<State> {
    pub fn device_ctx(&self) -> Option<DeviceContext> {
        let inner = unsafe { BufferRef::ref_from_ptr(self.frames().device_ref).ok()? };
        Some(unsafe { DeviceContext::from_buffer(inner) })
    }

    pub fn hwctx(&self) -> HwContext<'_, State> {
        self.hwctx_as::<State>()
    }

    pub fn initial_pool_size(&self) -> usize {
        self.frames().initial_pool_size.max(0) as usize
    }

    pub fn format(&self) -> PixelFormat {
        PixelFormat::from_raw(self.frames().format)
    }

    pub fn sw_format(&self) -> PixelFormat {
        PixelFormat::from_raw(self.frames().sw_format)
    }

    pub fn width(&self) -> u32 {
        self.frames().width.max(0) as u32
    }

    pub fn height(&self) -> u32 {
        self.frames().height.max(0) as u32
    }

    fn hwctx_as<S>(&self) -> HwContext<'_, S> {
        unsafe {
            let frames = &*self.inner.data_ptr::<AVHWFramesContext>();
            let Some(hwctx) = NonNull::new(frames.hwctx) else {
                return HwContext::Unknown;
            };
            let Some(device) = frames.device_ctx.as_ref() else {
                return HwContext::Unknown;
            };
            match device.type_ {
                AVHWDeviceType::AV_HWDEVICE_TYPE_VAAPI => {
                    HwContext::Vaapi(super::vaapi::Frames::from_raw(hwctx))
                }
                #[cfg(all(target_vendor = "apple", feature = "videotoolbox", ffmpeg_7_0))]
                AVHWDeviceType::AV_HWDEVICE_TYPE_VIDEOTOOLBOX => {
                    HwContext::VideoToolbox(super::videotoolbox::Frames::from_raw(hwctx))
                }
                #[cfg(all(target_os = "windows", feature = "d3d11"))]
                AVHWDeviceType::AV_HWDEVICE_TYPE_D3D11VA => {
                    HwContext::D3d11(super::d3d11::Frames::from_raw(hwctx))
                }
                #[cfg(all(feature = "vulkan", ffmpeg_6_1))]
                AVHWDeviceType::AV_HWDEVICE_TYPE_VULKAN => {
                    HwContext::Vulkan(super::vulkan::Frames::from_raw(hwctx))
                }
                #[cfg(all(target_os = "windows", feature = "d3d12", ffmpeg_7_0))]
                AVHWDeviceType::AV_HWDEVICE_TYPE_D3D12VA => {
                    HwContext::D3d12(super::d3d12::Frames::from_raw(hwctx))
                }
                _ => HwContext::Unknown,
            }
        }
    }

    fn frames(&self) -> &AVHWFramesContext {
        unsafe { &*self.inner.data_ptr::<AVHWFramesContext>() }
    }

    pub(crate) fn as_mut_ptr(&mut self) -> *mut AVBufferRef {
        self.inner.as_mut_ptr()
    }

    pub fn into_ptr(self) -> *mut AVBufferRef {
        self.inner.into_ptr()
    }
}

impl<'a, State> HwContext<'a, State> {
    pub fn get<K: HwContextKind<'a, State>>(self) -> Option<K::Output> {
        K::get(self)
    }
}

impl<'a, State> HwContextKind<'a, State> for super::vaapi::Vaapi {
    type Output = super::vaapi::Frames<'a, State>;

    fn get(ctx: HwContext<'a, State>) -> Option<Self::Output> {
        if let HwContext::Vaapi(vaapi) = ctx {
            Some(vaapi)
        } else {
            None
        }
    }
}

#[cfg(all(target_vendor = "apple", feature = "videotoolbox", ffmpeg_7_0))]
impl<'a, State> HwContextKind<'a, State> for super::videotoolbox::VideoToolbox {
    type Output = super::videotoolbox::Frames<'a, State>;

    fn get(ctx: HwContext<'a, State>) -> Option<Self::Output> {
        if let HwContext::VideoToolbox(videotoolbox) = ctx {
            Some(videotoolbox)
        } else {
            None
        }
    }
}

#[cfg(all(target_os = "windows", feature = "d3d11"))]
impl<'a, State> HwContextKind<'a, State> for super::d3d11::D3d11 {
    type Output = super::d3d11::Frames<'a, State>;

    fn get(ctx: HwContext<'a, State>) -> Option<Self::Output> {
        if let HwContext::D3d11(d3d11) = ctx {
            Some(d3d11)
        } else {
            None
        }
    }
}

#[cfg(all(feature = "vulkan", ffmpeg_6_1))]
impl<'a, State> HwContextKind<'a, State> for super::vulkan::Vulkan {
    type Output = super::vulkan::Frames<'a, State>;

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
    type Output = super::d3d12::Frames<'a, State>;

    fn get(ctx: HwContext<'a, State>) -> Option<Self::Output> {
        if let HwContext::D3d12(d3d12) = ctx {
            Some(d3d12)
        } else {
            None
        }
    }
}
