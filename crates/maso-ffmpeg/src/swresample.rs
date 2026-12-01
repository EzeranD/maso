// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::{
    ffi::c_int,
    ptr::{self, NonNull},
};

#[cfg(not(ffmpeg_5_1))]
use ffmsys::swr_alloc_set_opts;
#[cfg(ffmpeg_5_1)]
use ffmsys::swr_alloc_set_opts2;
use ffmsys::{
    SwrContext, av_frame_get_buffer, swr_convert, swr_free, swr_get_delay, swr_get_out_samples,
    swr_init,
};
use snafu::{OptionExt, ResultExt, Snafu};

use crate::util::{
    Code,
    channel_layout::{self, ChannelLayout, ChannelLayoutRef},
    frame::{self, Audio, Frame},
    sample::SampleFormat,
};

#[derive(Debug, Snafu)]
pub enum Error {
    #[snafu(display("invalid audio resampler configuration"))]
    InvalidConfiguration,
    #[snafu(display("failed to allocate resampler"))]
    Allocate,
    #[cfg(ffmpeg_5_1)]
    #[snafu(display("failed to configure resampler"))]
    Configure { source: Code },
    #[snafu(display("failed to initialize resampler"))]
    Initialize { source: Code },
    #[snafu(display(
        "input frame format, sample rate or channel layout differs from the resampler configuration"
    ))]
    InputMismatch,
    #[snafu(display("input frame has invalid audio data"))]
    InvalidInput,
    #[snafu(display("failed to get resampler output samples"))]
    OutputSamples { source: Code },
    #[snafu(display("failed to allocate resampler output frame"))]
    OutputFrame { source: frame::Error },
    #[snafu(display("failed to allocate resampler output samples"))]
    OutputBuffer { source: Code },
    #[snafu(display("failed to convert audio samples"))]
    Convert { source: Code },
    #[snafu(transparent)]
    ChannelLayout { source: channel_layout::Error },
    #[snafu(display("invalid sample count"))]
    InvalidSampleCount,
    #[snafu(display("invalid resampler timestamp"))]
    InvalidTimestamp,
    #[snafu(display("invalid compensation distance or sample delta"))]
    InvalidCompensation,
    #[snafu(display("failed to set resampler compensation"))]
    Compensation { source: Code },
    #[snafu(display("failed to drop output samples"))]
    DropOutput { source: Code },
    #[snafu(display("failed to inject silence"))]
    InjectSilence { source: Code },
}

pub struct Resampler {
    ptr: NonNull<SwrContext>,
    in_layout: ChannelLayout,
    in_format: SampleFormat,
    in_rate: c_int,
    out_layout: ChannelLayout,
    out_format: SampleFormat,
    out_rate: c_int,
}

fn validate(layout: &ChannelLayout, format: SampleFormat, rate: u32) -> Result<c_int, Error> {
    if rate == 0 || !layout.is_valid() || format.bytes_per_sample() == 0 {
        return InvalidConfigurationSnafu.fail();
    }
    rate.try_into().map_err(|_| Error::InvalidConfiguration)
}

impl Resampler {
    pub fn new(
        in_layout: ChannelLayout,
        in_format: SampleFormat,
        in_rate: u32,
        out_layout: ChannelLayout,
        out_format: SampleFormat,
        out_rate: u32,
    ) -> Result<Self, Error> {
        let in_rate = validate(&in_layout, in_format, in_rate)?;
        let out_rate = validate(&out_layout, out_format, out_rate)?;

        #[cfg(all(ffmpeg_5_1, not(ffmpeg_6_0)))]
        let (mut in_layout, mut out_layout) = (in_layout, out_layout);

        #[cfg(ffmpeg_5_1)]
        let ptr = {
            let mut ptr = ptr::null_mut();
            let result = unsafe {
                swr_alloc_set_opts2(
                    &raw mut ptr,
                    #[cfg(ffmpeg_6_0)]
                    out_layout.as_ptr(),
                    #[cfg(not(ffmpeg_6_0))]
                    out_layout.as_mut_ptr(),
                    out_format.as_raw(),
                    out_rate,
                    #[cfg(ffmpeg_6_0)]
                    in_layout.as_ptr(),
                    #[cfg(not(ffmpeg_6_0))]
                    in_layout.as_mut_ptr(),
                    in_format.as_raw(),
                    in_rate,
                    0,
                    ptr::null_mut(),
                )
            };
            if result < 0 {
                return Err(result.into()).context(ConfigureSnafu);
            }
            ptr
        };

        #[cfg(not(ffmpeg_5_1))]
        let ptr = {
            let in_mask = in_layout.mask().context(InvalidConfigurationSnafu)?;
            let out_mask = out_layout.mask().context(InvalidConfigurationSnafu)?;
            unsafe {
                swr_alloc_set_opts(
                    ptr::null_mut(),
                    out_mask as i64,
                    out_format.as_raw(),
                    out_rate,
                    in_mask as i64,
                    in_format.as_raw(),
                    in_rate,
                    0,
                    ptr::null_mut(),
                )
            }
        };

        let ptr = NonNull::new(ptr).context(AllocateSnafu)?;
        let resampler = Self {
            ptr,
            in_layout,
            in_format,
            in_rate,
            out_layout,
            out_format,
            out_rate,
        };
        let result = unsafe { swr_init(ptr.as_ptr()) };
        if result < 0 {
            return Err(result.into()).context(InitializeSnafu);
        }
        Ok(resampler)
    }

    pub fn input_channel_layout(&self) -> ChannelLayoutRef<'_> {
        self.in_layout.as_ref()
    }

    pub fn input_sample_format(&self) -> SampleFormat {
        self.in_format
    }

    pub fn input_sample_rate(&self) -> u32 {
        self.in_rate as u32
    }

    pub fn output_channel_layout(&self) -> ChannelLayoutRef<'_> {
        self.out_layout.as_ref()
    }

    pub fn output_sample_format(&self) -> SampleFormat {
        self.out_format
    }

    pub fn output_sample_rate(&self) -> u32 {
        self.out_rate as u32
    }

    pub fn convert(&mut self, input: &Frame<Audio>) -> Result<Frame<Audio>, Error> {
        let mut output = Frame::new().context(OutputFrameSnafu)?;
        self.convert_into(input, &mut output)?;
        Ok(output)
    }

    pub fn convert_into(
        &mut self,
        input: &Frame<Audio>,
        output: &mut Frame<Audio>,
    ) -> Result<usize, Error> {
        if input.format() != self.in_format
            || input.sample_rate() != self.input_sample_rate()
            || !input
                .channel_layout()
                .compare(self.input_channel_layout())?
        {
            return InputMismatchSnafu.fail();
        }
        let samples = unsafe { (*input.as_ptr()).nb_samples };
        if samples == 0 {
            self.prepare_output(output, 0)?;
            return Ok(0);
        }

        let (planes, _) = input
            .audio_planes(self.in_format)
            .context(InvalidInputSnafu)?;
        self.convert_samples(
            planes.as_ptr().cast::<*const u8>().cast_mut(),
            samples,
            output,
        )
    }

    pub fn flush(&mut self) -> Result<Option<Frame<Audio>>, Error> {
        let mut output = Frame::new().context(OutputFrameSnafu)?;
        Ok((self.flush_into(&mut output)? != 0).then_some(output))
    }

    pub fn flush_into(&mut self, output: &mut Frame<Audio>) -> Result<usize, Error> {
        self.convert_samples(ptr::null_mut(), 0, output)
    }

    pub fn output_samples(&self, input_samples: usize) -> Result<usize, Error> {
        let samples = c_int::try_from(input_samples).map_err(|_| Error::InvalidSampleCount)?;
        let bound = unsafe { swr_get_out_samples(self.ptr.as_ptr(), samples) };
        if bound < 0 {
            return Err(bound.into()).context(OutputSamplesSnafu);
        }
        Ok(bound as usize)
    }

    pub fn delay(&self, base: u32) -> i64 {
        unsafe { swr_get_delay(self.ptr.as_ptr(), i64::from(base)) }
    }

    pub fn next_pts(&mut self, pts: Option<i64>) -> Result<Option<i64>, Error> {
        if let Some(pts) = pts {
            let base = i64::from(self.in_rate) * i64::from(self.out_rate);
            let delay = unsafe { swr_get_delay(self.ptr.as_ptr(), base) };
            if pts == ffmsys::AV_NOPTS_VALUE || pts.checked_sub(delay).is_none() {
                return InvalidTimestampSnafu.fail();
            }
        }
        let next = unsafe {
            ffmsys::swr_next_pts(self.ptr.as_ptr(), pts.unwrap_or(ffmsys::AV_NOPTS_VALUE))
        };
        Ok((next != ffmsys::AV_NOPTS_VALUE).then_some(next))
    }

    pub fn set_compensation(&mut self, sample_delta: i32, distance: u32) -> Result<(), Error> {
        if sample_delta != 0 && sample_delta.unsigned_abs() >= distance {
            return InvalidCompensationSnafu.fail();
        }
        let distance = c_int::try_from(distance).map_err(|_| Error::InvalidCompensation)?;
        let result =
            unsafe { ffmsys::swr_set_compensation(self.ptr.as_ptr(), sample_delta, distance) };
        if result < 0 {
            return Err(result.into()).context(CompensationSnafu);
        }
        Ok(())
    }

    pub fn drop_output(&mut self, samples: usize) -> Result<(), Error> {
        let samples = c_int::try_from(samples).map_err(|_| Error::InvalidSampleCount)?;
        let result = unsafe { ffmsys::swr_drop_output(self.ptr.as_ptr(), samples) };
        if result < 0 {
            return Err(result.into()).context(DropOutputSnafu);
        }
        Ok(())
    }

    pub fn inject_silence(&mut self, samples: usize) -> Result<(), Error> {
        let samples = c_int::try_from(samples).map_err(|_| Error::InvalidSampleCount)?;
        let result = unsafe { ffmsys::swr_inject_silence(self.ptr.as_ptr(), samples) };
        if result < 0 {
            return Err(result.into()).context(InjectSilenceSnafu);
        }
        Ok(())
    }

    pub fn reset(&mut self) -> Result<(), Error> {
        *self = Self::new(
            self.in_layout.try_clone()?,
            self.in_format,
            self.input_sample_rate(),
            self.out_layout.try_clone()?,
            self.out_format,
            self.output_sample_rate(),
        )?;
        Ok(())
    }

    fn convert_samples(
        &mut self,
        input: *mut *const u8,
        samples: c_int,
        output: &mut Frame<Audio>,
    ) -> Result<usize, Error> {
        let capacity = self.output_samples(samples as usize)?.max(1) as c_int;
        self.prepare_output(output, capacity)?;
        let frame = output.as_mut_ptr();
        let converted = unsafe {
            swr_convert(
                self.ptr.as_ptr(),
                (*frame).extended_data,
                capacity,
                input,
                samples,
            )
        };
        if converted < 0 {
            unsafe { ffmsys::av_frame_unref(frame) };
            return Err(converted.into()).context(ConvertSnafu);
        }
        unsafe { (*frame).nb_samples = converted };
        Ok(converted as usize)
    }

    fn can_reuse_output(&self, frame: *const ffmsys::AVFrame, samples: c_int) -> bool {
        let frame = unsafe { &*frame };
        if frame.format != self.out_format.as_raw() as c_int
            || frame.sample_rate != self.out_rate
            || frame.nb_side_data != 0
            || !frame.metadata.is_null()
            || !frame.opaque.is_null()
            || frame.extended_data.is_null()
        {
            return false;
        }

        #[cfg(ffmpeg_5_1)]
        let layout = ChannelLayoutRef::from_raw(&frame.ch_layout);
        #[cfg(not(ffmpeg_5_1))]
        let layout = ChannelLayoutRef::from_raw(&frame.channel_layout, frame.channels);
        if !matches!(layout.compare(self.output_channel_layout()), Ok(true)) {
            return false;
        }

        let channels = self.out_layout.channels() as usize;
        let bytes_per_sample = self.out_format.bytes_per_sample();
        if channels == 0 || bytes_per_sample == 0 {
            return false;
        }
        let required = match usize::try_from(samples).ok().and_then(|samples| {
            samples.checked_mul(bytes_per_sample).and_then(|bytes| {
                if self.out_format.is_planar() {
                    Some(bytes)
                } else {
                    bytes.checked_mul(channels)
                }
            })
        }) {
            Some(required) => required,
            None => return false,
        };
        let Ok(linesize) = usize::try_from(frame.linesize[0]) else {
            return false;
        };
        if linesize < required {
            return false;
        }

        let planes = if self.out_format.is_planar() {
            channels
        } else {
            1
        };
        if planes > 8
            && (frame.extended_buf.is_null() || frame.nb_extended_buf < (planes - 8) as c_int)
        {
            return false;
        }

        (0..planes).all(|index| unsafe {
            let buf = if index < 8 {
                frame.buf[index]
            } else {
                *frame.extended_buf.add(index - 8)
            };
            !buf.is_null()
                && ffmsys::av_buffer_is_writable(buf) != 0
                && !(*frame.extended_data.add(index)).is_null()
        })
    }

    fn prepare_output(&self, output: &mut Frame<Audio>, samples: c_int) -> Result<(), Error> {
        let frame = output.as_mut_ptr();
        if samples > 0 && self.can_reuse_output(frame, samples) {
            unsafe {
                (*frame).pts = ffmsys::AV_NOPTS_VALUE;
                (*frame).best_effort_timestamp = ffmsys::AV_NOPTS_VALUE;
                #[cfg(not(ffmpeg_7_0))]
                {
                    (*frame).pkt_pos = -1;
                    (*frame).pkt_size = 0;
                }
                #[cfg(ffmpeg_6_0)]
                {
                    (*frame).duration = 0;
                }
                #[cfg(not(ffmpeg_6_0))]
                {
                    (*frame).pkt_duration = 0;
                }
                (*frame).nb_samples = samples;
            }
            return Ok(());
        }
        unsafe {
            ffmsys::av_frame_unref(frame);
            (*frame).format = self.out_format.as_raw() as c_int;
            (*frame).sample_rate = self.out_rate;
            #[cfg(ffmpeg_5_1)]
            self.output_channel_layout()
                .copy_into(&mut (*frame).ch_layout)?;
            #[cfg(not(ffmpeg_5_1))]
            {
                (*frame).channel_layout = self.out_layout.mask().unwrap_or(0);
                (*frame).channels = self.out_layout.channels() as c_int;
            }
            if samples > 0 {
                (*frame).nb_samples = samples;
                let result = av_frame_get_buffer(frame, 0);
                if result < 0 {
                    ffmsys::av_frame_unref(frame);
                    return Err(result.into()).context(OutputBufferSnafu);
                }
            }
        }
        Ok(())
    }
}

impl Resampler {
    pub fn as_ptr(&self) -> *const SwrContext {
        self.ptr.as_ptr()
    }
}

unsafe impl Send for Resampler {}

impl Drop for Resampler {
    fn drop(&mut self) {
        let mut ptr = self.ptr.as_ptr();
        unsafe { swr_free(&raw mut ptr) };
    }
}
