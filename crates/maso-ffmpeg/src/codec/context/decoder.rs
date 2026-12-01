// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::{
    Context, DecodeSubtitleError, Decoder, Error, GetFormatContext, Opened, ReceiveFrameError,
    ReceiveFrameFlags, SendPacketError, Unopened,
};
use crate::{
    codec::{packet::Packet, subtitle},
    util::{
        Rational,
        channel_layout::ChannelLayoutRef,
        frame::{Frame, Kind as FrameKind},
        media::{Audio, Kind, Subtitle, Video},
        pixel::PixelFormat,
        sample::SampleFormat,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Discard {
    None,
    Default,
    NonReference,
    Bidirectional,
    NonIntra,
    NonKey,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioServiceType {
    Main,
    Effects,
    VisuallyImpaired,
    HearingImpaired,
    Dialogue,
    Commentary,
    Emergency,
    VoiceOver,
    Karaoke,
}

impl<K: Kind> Context<Unopened, Decoder, K> {
    pub fn set_packet_time_base(&mut self, time_base: Rational) -> Result<(), Error> {
        self.inner.set_packet_time_base(time_base)
    }
}

impl Context<Unopened, Decoder, Video> {
    pub fn get_format<F>(&mut self, f: F)
    where
        F: Fn(&mut GetFormatContext<'_>, &[PixelFormat]) -> PixelFormat + Send + Sync + 'static,
    {
        self.inner.get_format(f);
    }
}

impl Context<Unopened, Decoder, Audio> {
    pub fn set_sample_rate(&mut self, rate: u32) -> Result<(), Error> {
        self.inner.set_sample_rate(rate)
    }

    pub fn set_channel_layout(&mut self, layout: ChannelLayoutRef<'_>) -> Result<(), Error> {
        self.inner.set_channel_layout(layout)
    }

    pub fn set_requested_sample_format(&mut self, format: SampleFormat) -> Result<(), Error> {
        self.inner.set_requested_sample_format(format)
    }
}

impl Context<Unopened, Decoder, Subtitle> {
    pub fn set_subtitle_char_encoding(&mut self, encoding: Option<&str>) -> Result<(), Error> {
        self.inner.set_subtitle_char_encoding(encoding)
    }
}

impl<K: Kind> Context<Opened, Decoder, K> {
    pub fn send_packet(&mut self, packet: Option<&Packet>) -> Result<(), SendPacketError>
    where
        K: FrameKind,
    {
        self.inner.send_packet(packet)
    }

    pub fn receive_frame(
        &mut self,
        frame: &mut Frame<K>,
        flags: Option<ReceiveFrameFlags>,
    ) -> Result<(), ReceiveFrameError>
    where
        K: FrameKind,
    {
        self.inner.receive_frame(frame, flags)
    }
}

impl Context<Opened, Decoder, Subtitle> {
    pub fn decode(
        &mut self,
        packet: &Packet,
    ) -> Result<Option<subtitle::Subtitle>, DecodeSubtitleError> {
        self.inner.decode_subtitle(packet)
    }

    pub fn subtitle_header(&self) -> Option<&[u8]> {
        self.inner.subtitle_header()
    }
}

impl<State, K: Kind> Context<State, Decoder, K> {
    pub fn packet_time_base(&self) -> Rational {
        self.inner.packet_time_base()
    }

    pub fn skip_frame(&mut self, discard: Discard) {
        self.inner.skip_frame(discard);
    }
}

impl<State> Context<State, Decoder, Audio> {
    pub fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }

    pub fn sample_format(&self) -> SampleFormat {
        self.inner.sample_format()
    }

    pub fn channel_layout(&self) -> ChannelLayoutRef<'_> {
        self.inner.channel_layout()
    }

    pub fn channels(&self) -> u32 {
        self.inner.channels()
    }

    pub fn frame_size(&self) -> u32 {
        self.inner.frame_size()
    }

    pub fn block_align(&self) -> u32 {
        self.inner.block_align()
    }

    pub fn audio_service_type(&self) -> Option<AudioServiceType> {
        self.inner.audio_service_type()
    }

    pub fn requested_sample_format(&self) -> SampleFormat {
        self.inner.requested_sample_format()
    }

    pub fn initial_padding(&self) -> u32 {
        self.inner.initial_padding()
    }

    pub fn trailing_padding(&self) -> u32 {
        self.inner.trailing_padding()
    }

    pub fn seek_preroll(&self) -> i32 {
        self.inner.seek_preroll()
    }

    pub fn delay(&self) -> u32 {
        self.inner.delay()
    }

    pub fn frame_duration(&self, frame_bytes: usize) -> Option<u32> {
        self.inner.frame_duration(frame_bytes)
    }
}

impl<State> Context<State, Decoder, Subtitle> {
    pub fn subtitle_char_encoding(&self) -> Option<&str> {
        self.inner.subtitle_char_encoding()
    }
}

impl From<Discard> for ffmsys::AVDiscard {
    fn from(discard: Discard) -> Self {
        match discard {
            Discard::None => Self::AVDISCARD_NONE,
            Discard::Default => Self::AVDISCARD_DEFAULT,
            Discard::NonReference => Self::AVDISCARD_NONREF,
            Discard::Bidirectional => Self::AVDISCARD_BIDIR,
            Discard::NonIntra => Self::AVDISCARD_NONINTRA,
            Discard::NonKey => Self::AVDISCARD_NONKEY,
            Discard::All => Self::AVDISCARD_ALL,
        }
    }
}
