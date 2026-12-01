// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::ffi::{CStr, c_int};

use ffmsys::{
    AVSampleFormat, av_get_bytes_per_sample, av_get_packed_sample_fmt, av_get_planar_sample_fmt,
    av_get_sample_fmt_name, av_sample_fmt_is_planar,
};
use snafu::{ResultExt, Snafu};

use super::{Code, frame::audio::SampleData};

#[derive(Debug, Snafu)]
pub enum Error {
    #[snafu(display("invalid sample buffer dimensions or alignment"))]
    InvalidSize,
    #[snafu(display("failed to calculate sample buffer size"))]
    BufferSize { source: Code },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SampleFormat(AVSampleFormat);

pub trait Sample: SampleData + Copy + 'static {
    const PACKED: SampleFormat;
    const PLANAR: SampleFormat;
}

impl SampleFormat {
    pub const NONE: Self = Self(AVSampleFormat::AV_SAMPLE_FMT_NONE);
    pub const U8: Self = Self(AVSampleFormat::AV_SAMPLE_FMT_U8);
    pub const U8P: Self = Self(AVSampleFormat::AV_SAMPLE_FMT_U8P);
    pub const I16: Self = Self(AVSampleFormat::AV_SAMPLE_FMT_S16);
    pub const I16P: Self = Self(AVSampleFormat::AV_SAMPLE_FMT_S16P);
    pub const I32: Self = Self(AVSampleFormat::AV_SAMPLE_FMT_S32);
    pub const I32P: Self = Self(AVSampleFormat::AV_SAMPLE_FMT_S32P);
    pub const I64: Self = Self(AVSampleFormat::AV_SAMPLE_FMT_S64);
    pub const I64P: Self = Self(AVSampleFormat::AV_SAMPLE_FMT_S64P);
    pub const F32: Self = Self(AVSampleFormat::AV_SAMPLE_FMT_FLT);
    pub const F32P: Self = Self(AVSampleFormat::AV_SAMPLE_FMT_FLTP);
    pub const F64: Self = Self(AVSampleFormat::AV_SAMPLE_FMT_DBL);
    pub const F64P: Self = Self(AVSampleFormat::AV_SAMPLE_FMT_DBLP);
    #[cfg(ffmpeg_9_1)]
    pub const DSD: Self = Self(AVSampleFormat::AV_SAMPLE_FMT_DSD);

    pub(crate) fn from_frame_format(format: c_int) -> Self {
        match format {
            n if n == Self::U8.0 as c_int => Self::U8,
            n if n == Self::U8P.0 as c_int => Self::U8P,
            n if n == Self::I16.0 as c_int => Self::I16,
            n if n == Self::I16P.0 as c_int => Self::I16P,
            n if n == Self::I32.0 as c_int => Self::I32,
            n if n == Self::I32P.0 as c_int => Self::I32P,
            n if n == Self::I64.0 as c_int => Self::I64,
            n if n == Self::I64P.0 as c_int => Self::I64P,
            n if n == Self::F32.0 as c_int => Self::F32,
            n if n == Self::F32P.0 as c_int => Self::F32P,
            n if n == Self::F64.0 as c_int => Self::F64,
            n if n == Self::F64P.0 as c_int => Self::F64P,
            #[cfg(ffmpeg_9_1)]
            n if n == Self::DSD.0 as c_int => Self::DSD,
            _ => Self::NONE,
        }
    }

    pub fn buffer_size(
        self,
        channels: u32,
        samples: usize,
        alignment: usize,
    ) -> Result<(usize, usize), Error> {
        if alignment != 0 && !alignment.is_power_of_two() {
            return Err(Error::InvalidSize);
        }
        let channels = c_int::try_from(channels).map_err(|_| Error::InvalidSize)?;
        let samples = c_int::try_from(samples).map_err(|_| Error::InvalidSize)?;
        let alignment = c_int::try_from(alignment).map_err(|_| Error::InvalidSize)?;
        let mut stride = 0;
        let size = unsafe {
            ffmsys::av_samples_get_buffer_size(
                &raw mut stride,
                channels,
                samples,
                self.0,
                alignment,
            )
        };
        if size < 0 {
            return Err(size.into()).context(BufferSizeSnafu);
        }
        Ok((size as usize, stride as usize))
    }

    pub fn is_planar(self) -> bool {
        unsafe { av_sample_fmt_is_planar(self.0) != 0 }
    }

    pub fn is_packed(self) -> bool {
        self.bytes_per_sample() != 0 && !self.is_planar()
    }

    pub fn bytes_per_sample(self) -> usize {
        unsafe { av_get_bytes_per_sample(self.0) as usize }
    }

    pub fn packed(self) -> Self {
        unsafe { Self(av_get_packed_sample_fmt(self.0)) }
    }

    pub fn planar(self) -> Self {
        unsafe { Self(av_get_planar_sample_fmt(self.0)) }
    }

    pub fn name(&self) -> Option<&str> {
        unsafe {
            let name = av_get_sample_fmt_name(self.0);
            if name.is_null() {
                return None;
            }
            CStr::from_ptr(name).to_str().ok()
        }
    }

    pub const fn from_raw(format: AVSampleFormat) -> Self {
        Self(format)
    }

    pub const fn as_raw(self) -> AVSampleFormat {
        self.0
    }
}

impl Sample for u8 {
    const PACKED: SampleFormat = SampleFormat::U8;
    const PLANAR: SampleFormat = SampleFormat::U8P;
}

impl Sample for i16 {
    const PACKED: SampleFormat = SampleFormat::I16;
    const PLANAR: SampleFormat = SampleFormat::I16P;
}

impl Sample for i32 {
    const PACKED: SampleFormat = SampleFormat::I32;
    const PLANAR: SampleFormat = SampleFormat::I32P;
}

impl Sample for i64 {
    const PACKED: SampleFormat = SampleFormat::I64;
    const PLANAR: SampleFormat = SampleFormat::I64P;
}

impl Sample for f32 {
    const PACKED: SampleFormat = SampleFormat::F32;
    const PLANAR: SampleFormat = SampleFormat::F32P;
}

impl Sample for f64 {
    const PACKED: SampleFormat = SampleFormat::F64;
    const PLANAR: SampleFormat = SampleFormat::F64P;
}
