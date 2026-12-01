// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::{
    ffi::{CStr, CString, c_uint},
    ptr::{self, NonNull},
    slice,
    sync::Arc,
};

use bitflags::bitflags;
use ffmsys::{
    AVAudioServiceType::*, AVCodecContext, avcodec_alloc_context3, avcodec_decode_subtitle2,
    avcodec_flush_buffers, avcodec_open2, avcodec_parameters_to_context, avcodec_receive_frame,
    avcodec_receive_packet, avcodec_send_frame, avcodec_send_packet,
};
use snafu::{OptionExt, ResultExt, ensure};

use super::{AudioServiceType, GetFormatContext, GetFormatFn};
use crate::{
    codec::{
        Codec, Mode,
        context::{
            Discard,
            error::{
                AllocCharEncodingSnafu, AllocContextSnafu, DecodeSubtitleError,
                DecodeSubtitleSnafu, Error, InvalidCharEncodingSnafu, InvalidPacketTimeBaseSnafu,
                OpenCodecSnafu, ReceiveFrameError, ReceivePacketError, SendFrameError,
                SendPacketError, SetParametersSnafu,
            },
            get_format::get_format,
        },
        packet::Packet,
        parameters::Parameters,
        subtitle::Subtitle,
    },
    util::{
        Code, Extensions, Rational,
        channel_layout::{self, ChannelLayoutRef},
        frame::{Frame, Kind as FrameKind},
        hardware::{DeviceContext, FramesContext, Initialized},
        media::Kind,
        pixel::PixelFormat,
        sample::SampleFormat,
    },
};

pub(super) struct Inner {
    pub(super) ptr: NonNull<AVCodecContext>,
}

bitflags! {
    #[derive(Default)]
    pub struct ReceiveFrameFlags: c_uint {
        const SYNCHRONOUS = 1 << 0;
    }
}

impl Inner {
    pub(super) fn new<M: Mode, K: Kind>(codec: Option<&Codec<M, K>>) -> Result<Self, Error> {
        unsafe {
            let codec_ptr = codec.map_or(ptr::null(), Codec::as_ptr);
            let ptr = avcodec_alloc_context3(codec_ptr);
            let mut inner = NonNull::new(ptr).context(AllocContextSnafu)?;
            inner.as_mut().opaque = Box::into_raw(Box::new(Extensions::new())).cast();
            Ok(Self { ptr: inner })
        }
    }

    pub(super) fn from_parameters<M: Mode, K: Kind>(
        parameters: &Parameters<K>,
        codec: Option<&Codec<M, K>>,
    ) -> Result<Self, Error> {
        unsafe {
            let mut ctx = Self::new(codec)?;
            let res = avcodec_parameters_to_context(ctx.as_mut_ptr(), parameters.as_ptr());
            if res < 0 {
                return Err(res.into()).context(SetParametersSnafu);
            }
            Ok(ctx)
        }
    }

    pub(super) fn open<M: Mode, K: Kind>(
        &mut self,
        codec: Option<&Codec<M, K>>,
    ) -> Result<(), Error> {
        #[cfg(not(ffmpeg_5_0))]
        if matches!(K::TYPE, crate::util::MediaType::Subtitle) {
            unsafe {
                self.ptr.as_mut().sub_text_format = ffmsys::FF_SUB_TEXT_FMT_ASS;
            }
        }

        unsafe {
            let res = avcodec_open2(
                self.as_mut_ptr(),
                codec.map_or(ptr::null(), Codec::as_ptr),
                ptr::null_mut(),
            );
            if res < 0 {
                return Err(res.into()).context(OpenCodecSnafu);
            }
            Ok(())
        }
    }

    pub(super) fn set_packet_time_base(&mut self, time_base: Rational) -> Result<(), Error> {
        ensure!(
            time_base.numerator > 0 && time_base.denominator > 0,
            InvalidPacketTimeBaseSnafu
        );
        unsafe { self.ptr.as_mut().pkt_timebase = time_base.into() };
        Ok(())
    }

    pub(super) fn set_width(&mut self, width: i32) {
        unsafe { self.ptr.as_mut().width = width };
    }

    pub(super) fn set_height(&mut self, height: i32) {
        unsafe { self.ptr.as_mut().height = height };
    }

    pub(super) fn get_format<F>(&mut self, f: F)
    where
        F: Fn(&mut GetFormatContext<'_>, &[PixelFormat]) -> PixelFormat + Send + Sync + 'static,
    {
        self.extensions_mut().insert(Arc::new(f) as GetFormatFn);
        let ptr = self.ptr.as_ptr();
        unsafe { (*ptr).get_format = Some(get_format) }
    }

    pub(super) fn set_frames_ctx(&mut self, frames: Option<FramesContext<Initialized>>) {
        unsafe {
            let hw_frames_ctx = &raw mut self.ptr.as_mut().hw_frames_ctx;
            ffmsys::av_buffer_unref(hw_frames_ctx);
            *hw_frames_ctx = frames.map_or(ptr::null_mut(), FramesContext::into_ptr);
        }
    }

    pub(super) fn set_device_ctx(&mut self, device: DeviceContext) {
        unsafe {
            let hw_device_ctx = &raw mut self.ptr.as_mut().hw_device_ctx;
            ffmsys::av_buffer_unref(hw_device_ctx);
            *hw_device_ctx = device.into_ptr();
        }
    }

    pub(super) fn set_subtitle_char_encoding(
        &mut self,
        encoding: Option<&str>,
    ) -> Result<(), Error> {
        let encoding = match encoding {
            Some(name) => {
                let name = CString::new(name).context(InvalidCharEncodingSnafu)?;
                NonNull::new(unsafe { ffmsys::av_strdup(name.as_ptr()) })
                    .context(AllocCharEncodingSnafu)?
                    .as_ptr()
            }
            None => ptr::null_mut(),
        };

        let ctx = unsafe { self.ptr.as_mut() };
        let previous = std::mem::replace(&mut ctx.sub_charenc, encoding);
        unsafe { ffmsys::av_free(previous.cast()) };
        Ok(())
    }
}

impl Inner {
    pub(super) fn send_packet(&mut self, packet: Option<&Packet>) -> Result<(), SendPacketError> {
        unsafe {
            let res = avcodec_send_packet(
                self.as_mut_ptr(),
                packet.map_or(ptr::null(), Packet::as_ptr),
            );
            if res < 0 {
                return Err(Code::from(res).into());
            }
            Ok(())
        }
    }

    pub(super) fn send_frame<K: FrameKind>(
        &mut self,
        frame: Option<&Frame<K>>,
    ) -> Result<(), SendFrameError> {
        unsafe {
            let res =
                avcodec_send_frame(self.as_mut_ptr(), frame.map_or(ptr::null(), Frame::as_ptr));
            if res < 0 {
                return Err(Code::from(res).into());
            }
            Ok(())
        }
    }

    pub(super) fn receive_packet(&mut self, packet: &mut Packet) -> Result<(), ReceivePacketError> {
        unsafe {
            let res = avcodec_receive_packet(self.as_mut_ptr(), packet.as_mut_ptr());
            if res < 0 {
                return Err(Code::from(res).into());
            }
            Ok(())
        }
    }

    pub(super) fn receive_frame<K: FrameKind>(
        &mut self,
        frame: &mut Frame<K>,
        flags: Option<ReceiveFrameFlags>,
    ) -> Result<(), ReceiveFrameError> {
        #[cfg(ffmpeg_9_0)]
        if let Some(flags) = flags {
            let mut ffmpeg_flags: c_uint = 0;
            if flags.contains(ReceiveFrameFlags::SYNCHRONOUS) {
                ffmpeg_flags |= ffmsys::AV_CODEC_RECEIVE_FRAME_FLAG_SYNCHRONOUS as c_uint;
            }
            let res = unsafe {
                use ffmsys::avcodec_receive_frame_flags;
                avcodec_receive_frame_flags(self.as_mut_ptr(), frame.as_mut_ptr(), ffmpeg_flags)
            };
            if res < 0 {
                return Err(Code::from(res).into());
            }
            return Ok(());
        }

        let res = unsafe { avcodec_receive_frame(self.as_mut_ptr(), frame.as_mut_ptr()) };
        if res < 0 {
            return Err(Code::from(res).into());
        }
        Ok(())
    }

    pub(super) fn flush(&mut self) {
        unsafe { avcodec_flush_buffers(self.as_mut_ptr()) }
    }

    pub(super) fn decode_subtitle(
        &mut self,
        packet: &Packet,
    ) -> Result<Option<Subtitle>, DecodeSubtitleError> {
        let mut subtitle = Subtitle::new();
        let mut got_subtitle = 0;
        let res = unsafe {
            avcodec_decode_subtitle2(
                self.as_mut_ptr(),
                subtitle.as_mut_ptr(),
                &raw mut got_subtitle,
                packet.as_ptr().cast_mut(),
            )
        };
        if res < 0 {
            return Err(Code::from(res)).context(DecodeSubtitleSnafu);
        }

        Ok((got_subtitle != 0).then_some(subtitle))
    }

    pub(super) fn subtitle_header(&self) -> Option<&[u8]> {
        let ctx = unsafe { self.ptr.as_ref() };
        let len = usize::try_from(ctx.subtitle_header_size).ok()?;
        if ctx.subtitle_header.is_null() || len == 0 {
            return None;
        }
        Some(unsafe { slice::from_raw_parts(ctx.subtitle_header, len) })
    }
}

impl Inner {
    pub(super) fn codec<M: Mode, K: Kind>(&self) -> Option<Codec<M, K>> {
        unsafe {
            let ptr = self.ptr.as_ref().codec;
            Codec::from_ptr(ptr)
        }
    }

    pub(super) fn extensions(&self) -> &Extensions {
        let ptr = self.ptr.as_ptr();
        unsafe { &*((*ptr).opaque.cast::<Extensions>()) }
    }

    pub(super) fn extensions_mut(&mut self) -> &mut Extensions {
        let ptr = self.ptr.as_ptr();
        unsafe { &mut *(*ptr).opaque.cast::<Extensions>() }
    }

    pub(super) fn sample_rate(&self) -> u32 {
        unsafe { self.ptr.as_ref().sample_rate.max(0) as u32 }
    }

    pub(super) fn sample_format(&self) -> SampleFormat {
        unsafe { SampleFormat::from_raw(self.ptr.as_ref().sample_fmt) }
    }

    pub(super) fn channel_layout(&self) -> ChannelLayoutRef<'_> {
        let raw = unsafe { self.ptr.as_ref() };
        #[cfg(ffmpeg_5_1)]
        {
            ChannelLayoutRef::from_raw(&raw.ch_layout)
        }
        #[cfg(not(ffmpeg_5_1))]
        {
            ChannelLayoutRef::from_raw(&raw.channel_layout, raw.channels)
        }
    }

    pub(super) fn channels(&self) -> u32 {
        self.channel_layout().channels()
    }

    pub(super) fn frame_size(&self) -> u32 {
        unsafe { self.ptr.as_ref().frame_size.max(0) as u32 }
    }

    pub(super) fn block_align(&self) -> u32 {
        unsafe { self.ptr.as_ref().block_align.max(0) as u32 }
    }

    pub(super) fn audio_service_type(&self) -> Option<AudioServiceType> {
        match unsafe { self.ptr.as_ref().audio_service_type } {
            AV_AUDIO_SERVICE_TYPE_MAIN => Some(AudioServiceType::Main),
            AV_AUDIO_SERVICE_TYPE_EFFECTS => Some(AudioServiceType::Effects),
            AV_AUDIO_SERVICE_TYPE_VISUALLY_IMPAIRED => Some(AudioServiceType::VisuallyImpaired),
            AV_AUDIO_SERVICE_TYPE_HEARING_IMPAIRED => Some(AudioServiceType::HearingImpaired),
            AV_AUDIO_SERVICE_TYPE_DIALOGUE => Some(AudioServiceType::Dialogue),
            AV_AUDIO_SERVICE_TYPE_COMMENTARY => Some(AudioServiceType::Commentary),
            AV_AUDIO_SERVICE_TYPE_EMERGENCY => Some(AudioServiceType::Emergency),
            AV_AUDIO_SERVICE_TYPE_VOICE_OVER => Some(AudioServiceType::VoiceOver),
            AV_AUDIO_SERVICE_TYPE_KARAOKE => Some(AudioServiceType::Karaoke),
            AV_AUDIO_SERVICE_TYPE_NB => None,
        }
    }

    pub(super) fn requested_sample_format(&self) -> SampleFormat {
        unsafe { SampleFormat::from_raw(self.ptr.as_ref().request_sample_fmt) }
    }

    pub(super) fn initial_padding(&self) -> u32 {
        unsafe { self.ptr.as_ref().initial_padding.max(0) as u32 }
    }

    pub(super) fn trailing_padding(&self) -> u32 {
        unsafe { self.ptr.as_ref().trailing_padding.max(0) as u32 }
    }

    pub(super) fn seek_preroll(&self) -> i32 {
        unsafe { self.ptr.as_ref().seek_preroll }
    }

    pub(super) fn delay(&self) -> u32 {
        unsafe { self.ptr.as_ref().delay.max(0) as u32 }
    }

    pub(super) fn frame_duration(&self, frame_bytes: usize) -> Option<u32> {
        let duration = unsafe {
            ffmsys::av_get_audio_frame_duration(self.ptr.as_ptr(), frame_bytes.try_into().ok()?)
        };
        (duration > 0).then_some(duration as u32)
    }

    pub(super) fn set_sample_rate(&mut self, rate: u32) -> Result<(), Error> {
        if rate == 0 {
            return Err(Error::InvalidSampleRate);
        }
        unsafe {
            self.ptr.as_mut().sample_rate =
                rate.try_into().map_err(|_| Error::InvalidSampleRate)?;
        }
        Ok(())
    }

    pub(super) fn set_channel_layout(&mut self, layout: ChannelLayoutRef<'_>) -> Result<(), Error> {
        if !layout.is_valid() {
            return Err(channel_layout::Error::InvalidLayout.into());
        }
        let context = unsafe { self.ptr.as_mut() };
        #[cfg(ffmpeg_5_1)]
        layout.copy_into(&mut context.ch_layout)?;
        #[cfg(not(ffmpeg_7_0))]
        {
            context.channel_layout = layout.mask().unwrap_or(0);
            context.channels = layout.channels() as i32;
        }
        Ok(())
    }

    pub(super) fn set_requested_sample_format(
        &mut self,
        format: SampleFormat,
    ) -> Result<(), Error> {
        if format != SampleFormat::NONE && format.bytes_per_sample() == 0 {
            return Err(Error::InvalidSampleFormat);
        }
        unsafe {
            self.ptr.as_mut().request_sample_fmt = format.as_raw();
        }
        Ok(())
    }

    pub(super) fn packet_time_base(&self) -> Rational {
        unsafe { self.ptr.as_ref().pkt_timebase.into() }
    }

    pub(super) fn width(&self) -> u32 {
        unsafe { self.ptr.as_ref().width.max(0) as u32 }
    }

    pub(super) fn height(&self) -> u32 {
        unsafe { self.ptr.as_ref().height.max(0) as u32 }
    }

    pub(super) fn device_ctx(&self) -> Option<DeviceContext> {
        unsafe {
            let ptr = self.ptr.as_ref().hw_device_ctx;
            DeviceContext::ref_from_ptr(ptr)
        }
    }

    pub(super) fn skip_frame(&mut self, discard: Discard) {
        unsafe {
            self.ptr.as_mut().skip_frame = discard.into();
        }
    }

    pub(super) fn subtitle_char_encoding(&self) -> Option<&str> {
        let encoding = unsafe { self.ptr.as_ref().sub_charenc };
        if encoding.is_null() {
            return None;
        }
        unsafe { CStr::from_ptr(encoding) }.to_str().ok()
    }

    pub(super) fn as_ptr(&self) -> *const AVCodecContext {
        self.ptr.as_ptr()
    }

    pub(super) fn as_mut_ptr(&mut self) -> *mut AVCodecContext {
        self.ptr.as_ptr()
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        unsafe {
            let mut avctx = self.ptr.as_ptr();
            let extensions = if (*avctx).opaque.is_null() {
                None
            } else {
                Some(Box::from_raw((*avctx).opaque.cast::<Extensions>()))
            };

            ffmsys::avcodec_free_context(&raw mut avctx);
            drop(extensions);
        }
    }
}
