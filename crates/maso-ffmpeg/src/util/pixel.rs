// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::{ffi::CStr, ptr::NonNull};

use bitflags::bitflags;
#[cfg(ffmpeg_7_0)]
use ffmsys::AV_PIX_FMT_FLAG_XYZ;
use ffmsys::{
    AV_PIX_FMT_FLAG_ALPHA, AV_PIX_FMT_FLAG_BAYER, AV_PIX_FMT_FLAG_BE, AV_PIX_FMT_FLAG_BITSTREAM,
    AV_PIX_FMT_FLAG_FLOAT, AV_PIX_FMT_FLAG_HWACCEL, AV_PIX_FMT_FLAG_PAL, AV_PIX_FMT_FLAG_PLANAR,
    AV_PIX_FMT_FLAG_RGB, AVComponentDescriptor, AVPixFmtDescriptor, AVPixelFormat,
    av_get_pix_fmt_name, av_pix_fmt_desc_get,
};

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelFormat(AVPixelFormat);

#[derive(Debug, Clone, Copy)]
pub struct Descriptor {
    ptr: NonNull<AVPixFmtDescriptor>,
}

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComponentDescriptor(AVComponentDescriptor);

bitflags! {
    pub struct Flags: u64 {
        const BE = AV_PIX_FMT_FLAG_BE as u64;
        const PAL = AV_PIX_FMT_FLAG_PAL as u64;
        const BITSTREAM = AV_PIX_FMT_FLAG_BITSTREAM as u64;
        const HWACCEL = AV_PIX_FMT_FLAG_HWACCEL as u64;
        const PLANAR = AV_PIX_FMT_FLAG_PLANAR as u64;
        const RGB = AV_PIX_FMT_FLAG_RGB as u64;
        const ALPHA = AV_PIX_FMT_FLAG_ALPHA as u64;
        const BAYER = AV_PIX_FMT_FLAG_BAYER as u64;
        const FLOAT = AV_PIX_FMT_FLAG_FLOAT as u64;
        #[cfg(ffmpeg_7_0)]
        const XYZ = AV_PIX_FMT_FLAG_XYZ as u64;
    }
}

impl PixelFormat {
    pub const NONE: Self = Self(AVPixelFormat::AV_PIX_FMT_NONE);
    pub const YUV420P: Self = Self(AVPixelFormat::AV_PIX_FMT_YUV420P);
    pub const RGB24: Self = Self(AVPixelFormat::AV_PIX_FMT_RGB24);
    pub const YUV422P: Self = Self(AVPixelFormat::AV_PIX_FMT_YUV422P);
    pub const YUV444P: Self = Self(AVPixelFormat::AV_PIX_FMT_YUV444P);
    pub const NV12: Self = Self(AVPixelFormat::AV_PIX_FMT_NV12);
    pub const NV21: Self = Self(AVPixelFormat::AV_PIX_FMT_NV21);
    pub const RGBA: Self = Self(AVPixelFormat::AV_PIX_FMT_RGBA);
    pub const BGRA: Self = Self(AVPixelFormat::AV_PIX_FMT_BGRA);
    pub const VAAPI: Self = Self(AVPixelFormat::AV_PIX_FMT_VAAPI);
    pub const YUV420P10LE: Self = Self(AVPixelFormat::AV_PIX_FMT_YUV420P10LE);
    pub const YUV422P10LE: Self = Self(AVPixelFormat::AV_PIX_FMT_YUV422P10LE);
    pub const YUV444P10LE: Self = Self(AVPixelFormat::AV_PIX_FMT_YUV444P10LE);
    pub const CUDA: Self = Self(AVPixelFormat::AV_PIX_FMT_CUDA);
    pub const VIDEOTOOLBOX: Self = Self(AVPixelFormat::AV_PIX_FMT_VIDEOTOOLBOX);
    pub const P010LE: Self = Self(AVPixelFormat::AV_PIX_FMT_P010LE);
    pub const P016LE: Self = Self(AVPixelFormat::AV_PIX_FMT_P016LE);
    pub const D3D11: Self = Self(AVPixelFormat::AV_PIX_FMT_D3D11);
    pub const DRM_PRIME: Self = Self(AVPixelFormat::AV_PIX_FMT_DRM_PRIME);
    pub const VULKAN: Self = Self(AVPixelFormat::AV_PIX_FMT_VULKAN);
    #[cfg(ffmpeg_7_0)]
    pub const D3D12: Self = Self(AVPixelFormat::AV_PIX_FMT_D3D12);

    pub fn name(&self) -> Option<&str> {
        unsafe {
            let ptr = av_get_pix_fmt_name(self.0);
            if ptr.is_null() {
                return None;
            }
            CStr::from_ptr(ptr).to_str().ok()
        }
    }

    pub fn descriptor(&self) -> Option<Descriptor> {
        unsafe { Descriptor::from_ptr(av_pix_fmt_desc_get(self.0)) }
    }

    pub fn chroma_width(&self, width: u32) -> Option<u32> {
        self.descriptor()?.chroma_width(width)
    }

    pub fn chroma_height(&self, height: u32) -> Option<u32> {
        self.descriptor()?.chroma_height(height)
    }
}

impl PixelFormat {
    pub fn from_raw(pixel_format: AVPixelFormat) -> Self {
        Self(pixel_format)
    }

    pub fn as_raw(&self) -> AVPixelFormat {
        self.0
    }
}

impl Descriptor {
    pub fn name(&self) -> Option<&str> {
        unsafe {
            let name = self.ptr.as_ref().name;
            if name.is_null() {
                return None;
            }
            CStr::from_ptr(name).to_str().ok()
        }
    }

    pub fn log2_chroma_w(&self) -> u8 {
        unsafe { self.ptr.as_ref().log2_chroma_w }
    }

    pub fn log2_chroma_h(&self) -> u8 {
        unsafe { self.ptr.as_ref().log2_chroma_h }
    }

    pub fn chroma_width(&self, width: u32) -> Option<u32> {
        if self.flags().contains(Flags::HWACCEL) {
            return None;
        }
        let divisor = 1u32.checked_shl(u32::from(self.log2_chroma_w()))?;
        Some(width.div_ceil(divisor))
    }

    pub fn chroma_height(&self, height: u32) -> Option<u32> {
        if self.flags().contains(Flags::HWACCEL) {
            return None;
        }
        let divisor = 1u32.checked_shl(u32::from(self.log2_chroma_h()))?;
        Some(height.div_ceil(divisor))
    }

    pub fn flags(&self) -> Flags {
        Flags::from_bits_retain(unsafe { self.ptr.as_ref().flags })
    }

    pub fn components(&self) -> &[ComponentDescriptor] {
        let descriptor = unsafe { self.ptr.as_ref() };
        let len = usize::from(descriptor.nb_components).min(descriptor.comp.len());
        unsafe { std::slice::from_raw_parts(descriptor.comp.as_ptr().cast(), len) }
    }

    pub fn alias(&self) -> Option<&str> {
        unsafe {
            let alias = self.ptr.as_ref().alias;
            if alias.is_null() {
                return None;
            }
            CStr::from_ptr(alias).to_str().ok()
        }
    }
}

impl Descriptor {
    pub unsafe fn from_ptr(ptr: *const AVPixFmtDescriptor) -> Option<Self> {
        Some(Self {
            ptr: NonNull::new(ptr.cast_mut())?,
        })
    }

    pub fn as_ptr(&self) -> *const AVPixFmtDescriptor {
        self.ptr.as_ptr()
    }
}

impl ComponentDescriptor {
    pub fn plane(&self) -> i32 {
        self.0.plane
    }

    pub fn step(&self) -> i32 {
        self.0.step
    }

    pub fn offset(&self) -> i32 {
        self.0.offset
    }

    pub fn shift(&self) -> i32 {
        self.0.shift
    }

    pub fn depth(&self) -> i32 {
        self.0.depth
    }
}
