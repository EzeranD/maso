// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#[cfg(ffmpeg_5_1)]
use std::{ffi::c_char, ptr};
use std::{
    ffi::{CStr, CString, NulError, c_int},
    fmt, iter,
    str::FromStr,
};

#[cfg(ffmpeg_5_1)]
use ffmsys::{AVChannelLayout, AVChannelOrder};
use snafu::{ResultExt, Snafu};

use super::Code;

#[derive(Debug, Snafu)]
pub enum Error {
    #[snafu(display("invalid channel count"))]
    InvalidChannelCount,
    #[snafu(display("invalid channel mask"))]
    InvalidMask,
    #[snafu(display("invalid channel layout"))]
    InvalidLayout,
    #[snafu(display("channel layout name contains a null byte"))]
    InvalidName { source: NulError },
    #[snafu(display("failed to parse channel layout"))]
    Parse { source: Code },
    #[snafu(display("failed to copy channel layout"))]
    Copy { source: Code },
    #[snafu(display("failed to describe channel layout"))]
    Describe { source: Code },
    #[snafu(display("failed to compare channel layouts"))]
    Compare { source: Code },
}

#[cfg(ffmpeg_5_1)]
pub struct ChannelLayout(AVChannelLayout);

#[cfg(not(ffmpeg_5_1))]
pub struct ChannelLayout(u64, c_int);

#[cfg(ffmpeg_5_1)]
#[derive(Clone, Copy)]
pub struct ChannelLayoutRef<'a>(&'a AVChannelLayout);

#[cfg(not(ffmpeg_5_1))]
#[derive(Clone, Copy)]
pub struct ChannelLayoutRef<'a>(&'a u64, c_int);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelOrder {
    Unspecified,
    Native,
    #[cfg(ffmpeg_5_1)]
    Custom,
    #[cfg(ffmpeg_5_1)]
    Ambisonic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct Channel(c_int);

#[cfg(ffmpeg_5_1)]
unsafe extern "C" {
    fn av_channel_from_string(name: *const c_char) -> c_int;
    fn av_channel_name(buf: *mut c_char, size: usize, channel: c_int) -> c_int;
    fn av_channel_description(buf: *mut c_char, size: usize, channel: c_int) -> c_int;
    fn av_channel_layout_channel_from_index(layout: *const AVChannelLayout, index: u32) -> c_int;
    fn av_channel_layout_index_from_channel(
        layout: *const AVChannelLayout,
        channel: c_int,
    ) -> c_int;
}

#[cfg(ffmpeg_5_1)]
fn describe(write: impl Fn(*mut c_char, usize) -> c_int) -> Result<String, Error> {
    let mut buf = vec![0u8; 64];
    loop {
        let len = write(buf.as_mut_ptr().cast(), buf.len());
        if len < 0 {
            return Err(len.into()).context(DescribeSnafu);
        }
        if (len as usize) < buf.len() {
            return Ok(CStr::from_bytes_until_nul(&buf)
                .map_err(|_| Error::InvalidLayout)?
                .to_string_lossy()
                .into_owned());
        }
        buf.resize(len as usize + 1, 0);
    }
}

impl ChannelLayout {
    pub fn default(channels: u32) -> Result<Self, Error> {
        let channels = c_int::try_from(channels).map_err(|_| Error::InvalidChannelCount)?;
        if channels == 0 {
            return Err(Error::InvalidChannelCount);
        }
        #[cfg(ffmpeg_5_1)]
        {
            let mut layout = Self::empty();
            unsafe { ffmsys::av_channel_layout_default(&raw mut layout.0, channels) };
            Ok(layout)
        }
        #[cfg(not(ffmpeg_5_1))]
        {
            let mask = unsafe { ffmsys::av_get_default_channel_layout(channels) };
            Ok(Self(mask as u64, channels))
        }
    }

    pub fn from_mask(mask: u64) -> Result<Self, Error> {
        if mask == 0 {
            return Err(Error::InvalidMask);
        }
        #[cfg(ffmpeg_5_1)]
        {
            let mut layout = Self::empty();
            if unsafe { ffmsys::av_channel_layout_from_mask(&raw mut layout.0, mask) } < 0 {
                return Err(Error::InvalidMask);
            }
            Ok(layout)
        }
        #[cfg(not(ffmpeg_5_1))]
        {
            Ok(Self(mask, mask.count_ones() as c_int))
        }
    }

    pub fn mono() -> Self {
        Self::from_mask(0x4).unwrap()
    }

    pub fn stereo() -> Self {
        Self::from_mask(0x3).unwrap()
    }

    pub fn surround_5_1() -> Self {
        Self::from_mask(0x60f).unwrap()
    }

    pub fn surround_7_1() -> Self {
        Self::from_mask(0x63f).unwrap()
    }

    pub fn iter() -> impl Iterator<Item = Result<Self, Error>> {
        #[cfg(ffmpeg_5_1)]
        {
            let mut opaque = ptr::null_mut();
            iter::from_fn(move || {
                let ptr = unsafe { ffmsys::av_channel_layout_standard(&raw mut opaque) };
                let layout = unsafe { ptr.as_ref()? };
                Some(ChannelLayoutRef(layout).try_to_owned())
            })
        }
        #[cfg(not(ffmpeg_5_1))]
        {
            let mut index = 0;
            iter::from_fn(move || {
                let mut mask = 0;
                let mut name = std::ptr::null();
                if unsafe { ffmsys::av_get_standard_channel_layout(index, &mut mask, &mut name) }
                    < 0
                {
                    return None;
                }
                index += 1;
                Some(Self::from_mask(mask))
            })
        }
    }

    pub fn try_clone(&self) -> Result<Self, Error> {
        self.as_ref().try_to_owned()
    }

    pub fn as_ref(&self) -> ChannelLayoutRef<'_> {
        #[cfg(ffmpeg_5_1)]
        {
            ChannelLayoutRef(&self.0)
        }
        #[cfg(not(ffmpeg_5_1))]
        {
            ChannelLayoutRef(&self.0, self.1)
        }
    }

    pub fn channels(&self) -> u32 {
        self.as_ref().channels()
    }

    pub fn mask(&self) -> Option<u64> {
        self.as_ref().mask()
    }

    pub fn order(&self) -> ChannelOrder {
        self.as_ref().order()
    }

    pub fn is_valid(&self) -> bool {
        self.as_ref().is_valid()
    }

    pub fn channel(&self, index: usize) -> Option<Channel> {
        self.as_ref().channel(index)
    }

    pub fn index(&self, channel: Channel) -> Option<usize> {
        self.as_ref().index(channel)
    }

    pub fn index_from_name(&self, name: &str) -> Option<usize> {
        self.as_ref().index_from_name(name)
    }

    pub fn channel_from_name(&self, name: &str) -> Option<Channel> {
        self.as_ref().channel_from_name(name)
    }

    pub fn subset(&self, mask: u64) -> u64 {
        self.as_ref().subset(mask)
    }

    pub fn compare(&self, other: &Self) -> Result<bool, Error> {
        self.as_ref().compare(other.as_ref())
    }

    pub fn description(&self) -> Result<String, Error> {
        self.as_ref().description()
    }

    #[cfg(ffmpeg_7_1)]
    pub fn ambisonic_order(&self) -> Option<u32> {
        self.as_ref().ambisonic_order()
    }
}

#[cfg(ffmpeg_5_1)]
impl ChannelLayout {
    pub fn as_ptr(&self) -> *const AVChannelLayout {
        &raw const self.0
    }

    #[cfg(not(ffmpeg_6_0))]
    pub(crate) fn as_mut_ptr(&mut self) -> *mut AVChannelLayout {
        &raw mut self.0
    }

    fn empty() -> Self {
        Self(unsafe { std::mem::zeroed() })
    }
}

impl FromStr for ChannelLayout {
    type Err = Error;

    fn from_str(name: &str) -> Result<Self, Error> {
        let name = CString::new(name).context(InvalidNameSnafu)?;
        #[cfg(ffmpeg_5_1)]
        let mut layout = Self::empty();
        #[cfg(not(ffmpeg_5_1))]
        let mut layout = Self(0, 0);

        #[cfg(ffmpeg_5_1)]
        let res =
            unsafe { ffmsys::av_channel_layout_from_string(&raw mut layout.0, name.as_ptr()) };
        #[cfg(not(ffmpeg_5_1))]
        let res = unsafe {
            ffmsys::av_get_extended_channel_layout(name.as_ptr(), &mut layout.0, &mut layout.1)
        };

        if res < 0 {
            return Err(res.into()).context(ParseSnafu);
        }
        Ok(layout)
    }
}

impl fmt::Display for ChannelLayout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_ref().fmt(f)
    }
}

impl Clone for ChannelLayout {
    fn clone(&self) -> Self {
        self.try_clone().expect("failed to copy channel layout")
    }
}

#[cfg(ffmpeg_5_1)]
impl Drop for ChannelLayout {
    fn drop(&mut self) {
        unsafe { ffmsys::av_channel_layout_uninit(&raw mut self.0) };
    }
}

impl ChannelLayoutRef<'_> {
    pub fn try_to_owned(&self) -> Result<ChannelLayout, Error> {
        #[cfg(ffmpeg_5_1)]
        {
            let mut layout = ChannelLayout::empty();
            let res = unsafe { ffmsys::av_channel_layout_copy(&raw mut layout.0, self.0) };
            if res < 0 {
                return Err(res.into()).context(CopySnafu);
            }
            Ok(layout)
        }
        #[cfg(not(ffmpeg_5_1))]
        {
            Ok(ChannelLayout(*self.0, self.1))
        }
    }

    pub fn channels(&self) -> u32 {
        #[cfg(ffmpeg_5_1)]
        let count = self.0.nb_channels;
        #[cfg(not(ffmpeg_5_1))]
        let count = self.1;
        count.max(0) as u32
    }

    pub fn mask(&self) -> Option<u64> {
        #[cfg(ffmpeg_5_1)]
        if self.order() == ChannelOrder::Native {
            return Some(unsafe { self.0.u.mask });
        }
        #[cfg(ffmpeg_5_1)]
        {
            None
        }
        #[cfg(not(ffmpeg_5_1))]
        {
            (*self.0 != 0).then_some(*self.0)
        }
    }

    pub fn order(&self) -> ChannelOrder {
        #[cfg(ffmpeg_5_1)]
        match self.0.order {
            AVChannelOrder::AV_CHANNEL_ORDER_NATIVE => ChannelOrder::Native,
            AVChannelOrder::AV_CHANNEL_ORDER_CUSTOM => ChannelOrder::Custom,
            AVChannelOrder::AV_CHANNEL_ORDER_AMBISONIC => ChannelOrder::Ambisonic,
            _ => ChannelOrder::Unspecified,
        }
        #[cfg(not(ffmpeg_5_1))]
        if *self.0 == 0 {
            ChannelOrder::Unspecified
        } else {
            ChannelOrder::Native
        }
    }

    pub fn is_valid(&self) -> bool {
        #[cfg(ffmpeg_5_1)]
        unsafe {
            ffmsys::av_channel_layout_check(self.0) != 0
        }
        #[cfg(not(ffmpeg_5_1))]
        {
            self.1 > 0 && (*self.0 == 0 || self.0.count_ones() == self.channels())
        }
    }

    pub fn channel(&self, index: usize) -> Option<Channel> {
        if index >= self.channels() as usize {
            return None;
        }
        #[cfg(ffmpeg_5_1)]
        {
            Channel::from_raw(unsafe { av_channel_layout_channel_from_index(self.0, index as u32) })
        }
        #[cfg(not(ffmpeg_5_1))]
        {
            let mask =
                unsafe { ffmsys::av_channel_layout_extract_channel(*self.0, index as c_int) };
            Channel::from_mask(mask)
        }
    }

    pub fn index(&self, channel: Channel) -> Option<usize> {
        #[cfg(ffmpeg_5_1)]
        let index = unsafe { av_channel_layout_index_from_channel(self.0, channel.0) };
        #[cfg(not(ffmpeg_5_1))]
        let index = unsafe { ffmsys::av_get_channel_layout_channel_index(*self.0, channel.mask()) };
        index.try_into().ok()
    }

    pub fn index_from_name(&self, name: &str) -> Option<usize> {
        #[cfg(ffmpeg_5_1)]
        {
            let name = CString::new(name).ok()?;
            let index =
                unsafe { ffmsys::av_channel_layout_index_from_string(self.0, name.as_ptr()) };
            index.try_into().ok()
        }
        #[cfg(not(ffmpeg_5_1))]
        {
            self.index(Channel::find_by_name(name)?)
        }
    }

    pub fn channel_from_name(&self, name: &str) -> Option<Channel> {
        self.channel(self.index_from_name(name)?)
    }

    pub fn subset(&self, mask: u64) -> u64 {
        #[cfg(ffmpeg_5_1)]
        unsafe {
            ffmsys::av_channel_layout_subset(self.0, mask)
        }
        #[cfg(not(ffmpeg_5_1))]
        {
            *self.0 & mask
        }
    }

    pub fn compare(&self, other: ChannelLayoutRef<'_>) -> Result<bool, Error> {
        #[cfg(ffmpeg_5_1)]
        {
            let res = unsafe { ffmsys::av_channel_layout_compare(self.0, other.0) };
            if res < 0 {
                return Err(res.into()).context(CompareSnafu);
            }
            Ok(res == 0)
        }
        #[cfg(not(ffmpeg_5_1))]
        {
            Ok(self.0 == other.0 && self.1 == other.1)
        }
    }

    pub fn description(&self) -> Result<String, Error> {
        #[cfg(ffmpeg_5_1)]
        {
            describe(|buf, len| unsafe { ffmsys::av_channel_layout_describe(self.0, buf, len) })
        }
        #[cfg(not(ffmpeg_5_1))]
        {
            let mut buf = vec![0u8; 512];
            loop {
                let size = c_int::try_from(buf.len()).map_err(|_| Error::InvalidLayout)?;
                unsafe {
                    ffmsys::av_get_channel_layout_string(buf.as_mut_ptr(), size, self.1, *self.0);
                }
                let text = CStr::from_bytes_until_nul(&buf).map_err(|_| Error::InvalidLayout)?;
                if text.to_bytes().len() < buf.len() - 1 {
                    return Ok(text.to_string_lossy().into_owned());
                }
                if buf.len() > i32::MAX as usize / 2 {
                    return Err(Error::InvalidLayout);
                }
                buf.resize(buf.len() * 2, 0);
            }
        }
    }

    #[cfg(ffmpeg_7_1)]
    pub fn ambisonic_order(&self) -> Option<u32> {
        unsafe { ffmsys::av_channel_layout_ambisonic_order(self.0) }
            .try_into()
            .ok()
    }
}

impl<'a> ChannelLayoutRef<'a> {
    #[cfg(ffmpeg_5_1)]
    pub fn as_ptr(&self) -> *const AVChannelLayout {
        self.0
    }

    #[cfg(ffmpeg_5_1)]
    pub(crate) fn copy_into(self, target: &mut AVChannelLayout) -> Result<(), Error> {
        let mut copy = self.try_to_owned()?;
        std::mem::swap(target, &mut copy.0);
        Ok(())
    }

    #[cfg(ffmpeg_5_1)]
    pub(crate) fn from_raw(layout: &'a AVChannelLayout) -> Self {
        Self(layout)
    }

    #[cfg(not(ffmpeg_5_1))]
    pub(crate) fn from_raw(mask: &'a u64, channels: c_int) -> Self {
        Self(mask, channels)
    }
}

impl fmt::Display for ChannelLayoutRef<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.description().map_err(|_| fmt::Error)?)
    }
}

impl Channel {
    pub const FRONT_LEFT: Self = Self(0);
    pub const FRONT_RIGHT: Self = Self(1);
    pub const FRONT_CENTER: Self = Self(2);
    pub const LOW_FREQUENCY: Self = Self(3);
    pub const BACK_LEFT: Self = Self(4);
    pub const BACK_RIGHT: Self = Self(5);
    pub const FRONT_LEFT_OF_CENTER: Self = Self(6);
    pub const FRONT_RIGHT_OF_CENTER: Self = Self(7);
    pub const BACK_CENTER: Self = Self(8);
    pub const SIDE_LEFT: Self = Self(9);
    pub const SIDE_RIGHT: Self = Self(10);
    pub const TOP_CENTER: Self = Self(11);
    pub const TOP_FRONT_LEFT: Self = Self(12);
    pub const TOP_FRONT_CENTER: Self = Self(13);
    pub const TOP_FRONT_RIGHT: Self = Self(14);
    pub const TOP_BACK_LEFT: Self = Self(15);
    pub const TOP_BACK_CENTER: Self = Self(16);
    pub const TOP_BACK_RIGHT: Self = Self(17);
    pub const STEREO_LEFT: Self = Self(29);
    pub const STEREO_RIGHT: Self = Self(30);
    pub const WIDE_LEFT: Self = Self(31);
    pub const WIDE_RIGHT: Self = Self(32);
    pub const SURROUND_DIRECT_LEFT: Self = Self(33);
    pub const SURROUND_DIRECT_RIGHT: Self = Self(34);
    pub const LOW_FREQUENCY_2: Self = Self(35);
    pub const TOP_SIDE_LEFT: Self = Self(36);
    pub const TOP_SIDE_RIGHT: Self = Self(37);
    pub const BOTTOM_FRONT_CENTER: Self = Self(38);
    pub const BOTTOM_FRONT_LEFT: Self = Self(39);
    pub const BOTTOM_FRONT_RIGHT: Self = Self(40);
    #[cfg(ffmpeg_7_1)]
    pub const SIDE_SURROUND_LEFT: Self = Self(41);
    #[cfg(ffmpeg_7_1)]
    pub const SIDE_SURROUND_RIGHT: Self = Self(42);
    #[cfg(ffmpeg_7_1)]
    pub const TOP_SURROUND_LEFT: Self = Self(43);
    #[cfg(ffmpeg_7_1)]
    pub const TOP_SURROUND_RIGHT: Self = Self(44);
    #[cfg(ffmpeg_8_0)]
    pub const BINAURAL_LEFT: Self = Self(61);
    #[cfg(ffmpeg_8_0)]
    pub const BINAURAL_RIGHT: Self = Self(62);
    #[cfg(ffmpeg_5_1)]
    pub const UNUSED: Self = Self(512);
    #[cfg(ffmpeg_5_1)]
    pub const UNKNOWN: Self = Self(768);
    #[cfg(ffmpeg_5_1)]
    pub const AMBISONIC_BASE: Self = Self(1024);
    #[cfg(ffmpeg_5_1)]
    pub const AMBISONIC_END: Self = Self(2047);

    pub fn find_by_name(name: &str) -> Option<Self> {
        #[cfg(ffmpeg_5_1)]
        {
            let name = CString::new(name).ok()?;
            Self::from_raw(unsafe { av_channel_from_string(name.as_ptr()) })
        }
        #[cfg(not(ffmpeg_5_1))]
        {
            for id in 0..64 {
                let ptr = unsafe { ffmsys::av_get_channel_name(1u64 << id) };
                if ptr.is_null() {
                    continue;
                }
                if unsafe { CStr::from_ptr(ptr) }.to_str().ok() == Some(name) {
                    return Some(Self(id));
                }
            }
            None
        }
    }

    pub fn name(self) -> Result<String, Error> {
        #[cfg(ffmpeg_5_1)]
        {
            describe(|buf, len| unsafe { av_channel_name(buf, len, self.0) })
        }
        #[cfg(not(ffmpeg_5_1))]
        {
            let ptr = unsafe { ffmsys::av_get_channel_name(self.mask()) };
            if ptr.is_null() {
                return Err(Error::InvalidMask);
            }
            Ok(unsafe { CStr::from_ptr(ptr) }
                .to_string_lossy()
                .into_owned())
        }
    }

    pub fn description(self) -> Result<String, Error> {
        #[cfg(ffmpeg_5_1)]
        {
            describe(|buf, len| unsafe { av_channel_description(buf, len, self.0) })
        }
        #[cfg(not(ffmpeg_5_1))]
        {
            let ptr = unsafe { ffmsys::av_get_channel_description(self.mask()) };
            if ptr.is_null() {
                return Err(Error::InvalidMask);
            }
            Ok(unsafe { CStr::from_ptr(ptr) }
                .to_string_lossy()
                .into_owned())
        }
    }

    pub fn from_raw(id: c_int) -> Option<Self> {
        match id {
            0..=63 => Some(Self(id)),
            #[cfg(ffmpeg_5_1)]
            512 | 768 | 1024..=i32::MAX => Some(Self(id)),
            _ => None,
        }
    }

    pub const fn as_raw(self) -> c_int {
        self.0
    }

    #[cfg(not(ffmpeg_5_1))]
    fn mask(self) -> u64 {
        1u64 << self.0
    }

    #[cfg(not(ffmpeg_5_1))]
    fn from_mask(mask: u64) -> Option<Self> {
        mask.is_power_of_two()
            .then(|| Self(mask.trailing_zeros() as c_int))
    }
}
