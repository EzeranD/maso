// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::{ffi::c_int, mem, slice};

use bitflags::bitflags;
use ffmsys::{
    AV_HWFRAME_MAP_DIRECT, AV_HWFRAME_MAP_READ, AVPixelFormat, av_frame_apply_cropping,
    av_hwframe_map,
};
use snafu::ResultExt;

use super::{ApplyCropSnafu, CropFlags, Error, Frame, InvalidCropSnafu, MapSnafu, Video};
use crate::util::{
    Code, Rational,
    color::{
        AlphaMode, ChromaLocation, ColorPrimaries, ColorRange, ColorSpace, ColorTransfer,
        PictureType,
    },
    hardware,
    pixel::{Flags, PixelFormat},
};

pub enum Data<'a> {
    Unknown,
    Software(Software<'a>),
    Vaapi(hardware::vaapi::Data<'a>),
    #[cfg(all(target_vendor = "apple", feature = "videotoolbox"))]
    VideoToolbox(hardware::videotoolbox::Data<'a>),
    #[cfg(all(target_os = "windows", feature = "d3d11"))]
    D3d11(hardware::d3d11::Data<'a>),
    #[cfg(unix)]
    Drm(hardware::drm::Data<'a>),
    #[cfg(feature = "vulkan")]
    Vulkan(hardware::vulkan::Data<'a>),
    #[cfg(all(target_os = "windows", feature = "d3d12", ffmpeg_7_0))]
    D3d12(hardware::d3d12::Data<'a>),
}

pub struct Software<'a> {
    frame: &'a Frame<Video>,
}

pub trait DataKind<'a>: private::Sealed {
    type Output;

    fn get(data: Data<'a>) -> Option<Self::Output>;
}

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub struct MapFlags: c_int {
        const READ = AV_HWFRAME_MAP_READ as c_int;
        const DIRECT = AV_HWFRAME_MAP_DIRECT as c_int;
    }
}

pub(crate) fn map_frame(
    src: &Frame<Video>,
    format: Option<PixelFormat>,
    flags: MapFlags,
) -> Result<Frame<Video>, Error> {
    let mut dst = Frame::new()?;
    let dst_ptr = dst.as_mut_ptr();
    let flags = (MapFlags::from_bits_truncate(flags.bits()) | MapFlags::READ).bits();
    let res = unsafe {
        if let Some(format) = format {
            (*dst_ptr).format = format.as_raw() as c_int;
        }
        av_hwframe_map(dst_ptr, src.as_ptr(), flags)
    };
    if res < 0 {
        return Err(res.into()).context(MapSnafu);
    }
    Ok(dst)
}

impl Frame<Video> {
    pub fn width(&self) -> u32 {
        unsafe { self.ptr.as_ref().width.max(0) as u32 }
    }

    pub fn height(&self) -> u32 {
        unsafe { self.ptr.as_ref().height.max(0) as u32 }
    }

    pub fn format(&self) -> PixelFormat {
        unsafe {
            let format = self.ptr.as_ref().format;
            if format < 0 {
                PixelFormat::NONE
            } else {
                PixelFormat::from_raw(mem::transmute(format))
            }
        }
    }

    pub fn picture_type(&self) -> PictureType {
        unsafe { self.ptr.as_ref().pict_type }.into()
    }

    pub fn sample_aspect_ratio(&self) -> Rational {
        unsafe { self.ptr.as_ref().sample_aspect_ratio }.into()
    }

    pub fn repeat_pict(&self) -> i32 {
        unsafe { self.ptr.as_ref().repeat_pict }
    }

    pub fn color_range(&self) -> ColorRange {
        unsafe { self.ptr.as_ref().color_range }.into()
    }

    pub fn color_primaries(&self) -> ColorPrimaries {
        unsafe { self.ptr.as_ref().color_primaries }.into()
    }

    pub fn color_trc(&self) -> ColorTransfer {
        unsafe { self.ptr.as_ref().color_trc }.into()
    }

    pub fn color_space(&self) -> ColorSpace {
        unsafe { self.ptr.as_ref().colorspace }.into()
    }

    pub fn chroma_location(&self) -> ChromaLocation {
        unsafe { self.ptr.as_ref().chroma_location }.into()
    }

    pub fn crop_top(&self) -> usize {
        unsafe { self.ptr.as_ref().crop_top }
    }

    pub fn crop_bottom(&self) -> usize {
        unsafe { self.ptr.as_ref().crop_bottom }
    }

    pub fn crop_left(&self) -> usize {
        unsafe { self.ptr.as_ref().crop_left }
    }

    pub fn crop_right(&self) -> usize {
        unsafe { self.ptr.as_ref().crop_right }
    }

    #[cfg(ffmpeg_8_1)]
    pub fn alpha_mode(&self) -> AlphaMode {
        unsafe { self.ptr.as_ref().alpha_mode }.into()
    }

    pub fn data(&self) -> Data<'_> {
        let format = self.format();
        match format.as_raw() {
            AVPixelFormat::AV_PIX_FMT_VAAPI => {
                hardware::vaapi::Data::new(self).map_or(Data::Unknown, Data::Vaapi)
            }
            #[cfg(all(target_vendor = "apple", feature = "videotoolbox"))]
            AVPixelFormat::AV_PIX_FMT_VIDEOTOOLBOX => {
                hardware::videotoolbox::Data::new(self).map_or(Data::Unknown, Data::VideoToolbox)
            }
            #[cfg(all(target_os = "windows", feature = "d3d11"))]
            AVPixelFormat::AV_PIX_FMT_D3D11 => {
                hardware::d3d11::Data::new(self).map_or(Data::Unknown, Data::D3d11)
            }
            #[cfg(unix)]
            AVPixelFormat::AV_PIX_FMT_DRM_PRIME => {
                hardware::drm::Data::new(self).map_or(Data::Unknown, Data::Drm)
            }
            #[cfg(feature = "vulkan")]
            AVPixelFormat::AV_PIX_FMT_VULKAN => {
                hardware::vulkan::Data::new(self).map_or(Data::Unknown, Data::Vulkan)
            }
            #[cfg(all(target_os = "windows", feature = "d3d12", ffmpeg_7_0))]
            AVPixelFormat::AV_PIX_FMT_D3D12 => {
                hardware::d3d12::Data::new(self).map_or(Data::Unknown, Data::D3d12)
            }
            _ if format
                .descriptor()
                .is_some_and(|d| !d.flags().contains(Flags::HWACCEL)) =>
            {
                Data::Software(Software { frame: self })
            }
            _ => Data::Unknown,
        }
    }

    pub fn apply_crop(&mut self, flags: Option<CropFlags>) -> Result<(), Error> {
        unsafe {
            let res = av_frame_apply_cropping(self.as_mut_ptr(), flags.unwrap_or_default().bits());
            if res == Code::RANGE.as_raw() {
                return InvalidCropSnafu.fail();
            }
            if res < 0 {
                return Err(res.into()).context(ApplyCropSnafu);
            }
            Ok(())
        }
    }
}

impl<'a> Data<'a> {
    pub fn get<K: DataKind<'a>>(self) -> Option<K::Output> {
        K::get(self)
    }
}

impl Software<'_> {
    pub fn chroma_width(&self) -> Option<u32> {
        self.frame.format().chroma_width(self.frame.width())
    }

    pub fn chroma_height(&self) -> Option<u32> {
        self.frame.format().chroma_height(self.frame.height())
    }

    pub fn plane_count(&self) -> usize {
        unsafe {
            self.frame
                .ptr
                .as_ref()
                .data
                .iter()
                .take_while(|ptr| !ptr.is_null())
                .count()
        }
    }

    pub fn stride(&self, index: usize) -> Option<i32> {
        if index >= self.plane_count() {
            return None;
        }
        Some(unsafe { self.frame.ptr.as_ref().linesize[index] })
    }

    pub fn plane(&self, index: usize) -> Option<&[u8]> {
        let stride = self.stride(index)?;
        if stride < 0 {
            return None;
        }
        let height = match (self.frame.height(), index) {
            (0, _) => return None,
            (_, 1 | 2) => self.chroma_height()?,
            (height, _) => height,
        };
        let len = stride as usize * height as usize;
        let data = unsafe { self.frame.ptr.as_ref().data[index] };
        Some(unsafe { slice::from_raw_parts(data, len) })
    }
}

impl<'a> DataKind<'a> for Software<'a> {
    type Output = Software<'a>;

    fn get(data: Data<'a>) -> Option<Self::Output> {
        if let Data::Software(software) = data {
            Some(software)
        } else {
            None
        }
    }
}

impl private::Sealed for Software<'_> {}

pub(crate) mod private {
    pub trait Sealed {}
}
