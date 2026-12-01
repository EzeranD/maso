// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::{marker::PhantomData, mem, ptr, slice};

pub(crate) use private::SampleData;

use super::{Audio, Frame};
use crate::util::{
    channel_layout::ChannelLayoutRef,
    sample::{Sample, SampleFormat},
};

pub enum Data<'a> {
    Unknown,
    #[cfg(ffmpeg_9_1)]
    Dsd(&'a [u8]),
    PackedU8(&'a [u8]),
    PackedI16(&'a [i16]),
    PackedI32(&'a [i32]),
    PackedI64(&'a [i64]),
    PackedF32(&'a [f32]),
    PackedF64(&'a [f64]),
    PlanarU8(Planes<'a, u8>),
    PlanarI16(Planes<'a, i16>),
    PlanarI32(Planes<'a, i32>),
    PlanarI64(Planes<'a, i64>),
    PlanarF32(Planes<'a, f32>),
    PlanarF64(Planes<'a, f64>),
}

pub trait DataKind<'a>: private::Sealed {
    type Output;

    fn get(data: Data<'a>) -> Option<Self::Output>;
}

pub struct Packed<T: Sample>(PhantomData<T>);
pub struct Planar<T: Sample>(PhantomData<T>);

#[derive(Clone, Copy)]
pub struct Planes<'a, T: Sample> {
    pointers: &'a [*mut u8],
    samples: usize,
    sample: PhantomData<T>,
}

pub struct PlanesIter<'a, T: Sample>(Planes<'a, T>);

impl Frame<Audio> {
    pub fn samples(&self) -> usize {
        unsafe { self.ptr.as_ref().nb_samples.max(0) as usize }
    }

    pub fn format(&self) -> SampleFormat {
        SampleFormat::from_frame_format(unsafe { self.ptr.as_ref().format })
    }

    pub fn data(&self) -> Data<'_> {
        let format = self.format();
        let Some((pointers, len)) = self.audio_planes(format) else {
            return Data::Unknown;
        };

        match format {
            <u8 as Sample>::PACKED => Planes::<u8>::new(pointers, len)
                .and_then(|planes| planes.plane(0))
                .map_or(Data::Unknown, Data::PackedU8),
            <u8 as Sample>::PLANAR => {
                Planes::<u8>::new(pointers, len).map_or(Data::Unknown, Data::PlanarU8)
            }
            <i16 as Sample>::PACKED => Planes::<i16>::new(pointers, len)
                .and_then(|planes| planes.plane(0))
                .map_or(Data::Unknown, Data::PackedI16),
            <i16 as Sample>::PLANAR => {
                Planes::<i16>::new(pointers, len).map_or(Data::Unknown, Data::PlanarI16)
            }
            <i32 as Sample>::PACKED => Planes::<i32>::new(pointers, len)
                .and_then(|planes| planes.plane(0))
                .map_or(Data::Unknown, Data::PackedI32),
            <i32 as Sample>::PLANAR => {
                Planes::<i32>::new(pointers, len).map_or(Data::Unknown, Data::PlanarI32)
            }
            <i64 as Sample>::PACKED => Planes::<i64>::new(pointers, len)
                .and_then(|planes| planes.plane(0))
                .map_or(Data::Unknown, Data::PackedI64),
            <i64 as Sample>::PLANAR => {
                Planes::<i64>::new(pointers, len).map_or(Data::Unknown, Data::PlanarI64)
            }
            <f32 as Sample>::PACKED => Planes::<f32>::new(pointers, len)
                .and_then(|planes| planes.plane(0))
                .map_or(Data::Unknown, Data::PackedF32),
            <f32 as Sample>::PLANAR => {
                Planes::<f32>::new(pointers, len).map_or(Data::Unknown, Data::PlanarF32)
            }
            <f64 as Sample>::PACKED => Planes::<f64>::new(pointers, len)
                .and_then(|planes| planes.plane(0))
                .map_or(Data::Unknown, Data::PackedF64),
            <f64 as Sample>::PLANAR => {
                Planes::<f64>::new(pointers, len).map_or(Data::Unknown, Data::PlanarF64)
            }
            #[cfg(ffmpeg_9_1)]
            SampleFormat::DSD => Data::Dsd(unsafe { slice::from_raw_parts(pointers[0], len) }),
            _ => Data::Unknown,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        unsafe { self.ptr.as_ref().sample_rate.max(0) as u32 }
    }

    pub fn channels(&self) -> u32 {
        self.channel_layout().channels()
    }

    pub fn channel_layout(&self) -> ChannelLayoutRef<'_> {
        let frame = unsafe { self.ptr.as_ref() };
        #[cfg(ffmpeg_5_1)]
        {
            ChannelLayoutRef::from_raw(&frame.ch_layout)
        }
        #[cfg(not(ffmpeg_5_1))]
        {
            ChannelLayoutRef::from_raw(&frame.channel_layout, frame.channels)
        }
    }

    pub fn plane_count(&self) -> usize {
        let format = self.format();
        if format.is_planar() {
            self.channels() as usize
        } else {
            usize::from(format.is_packed() && self.channels() > 0)
        }
    }

    pub fn stride(&self) -> usize {
        unsafe { self.ptr.as_ref().linesize[0].max(0) as usize }
    }

    pub fn duration(&self) -> Option<i64> {
        let frame = unsafe { self.ptr.as_ref() };
        #[cfg(ffmpeg_6_0)]
        let duration = frame.duration;
        #[cfg(not(ffmpeg_6_0))]
        let duration = frame.pkt_duration;
        (duration > 0).then_some(duration)
    }

    pub(crate) fn audio_planes(&self, format: SampleFormat) -> Option<(&[*mut u8], usize)> {
        let frame = unsafe { self.ptr.as_ref() };
        let channels = self.channels() as usize;
        let samples = usize::try_from(frame.nb_samples).ok()?;
        let bytes_per_sample = format.bytes_per_sample();
        if channels == 0 || bytes_per_sample == 0 || frame.extended_data.is_null() {
            return None;
        }

        let (count, len) = if format.is_planar() {
            (channels, samples)
        } else {
            (1, samples.checked_mul(channels)?)
        };
        let bytes = len.checked_mul(bytes_per_sample)?;
        if bytes > usize::try_from(frame.linesize[0]).ok()?
            || bytes > isize::MAX as usize
            || count > isize::MAX as usize / mem::size_of::<*mut u8>()
            || (ptr::eq(frame.extended_data, frame.data.as_ptr()) && count > frame.data.len())
        {
            return None;
        }

        let pointers = unsafe { slice::from_raw_parts(frame.extended_data, count) };
        pointers
            .iter()
            .all(|p| !p.is_null())
            .then_some((pointers, len))
    }
}

impl<'a> Data<'a> {
    pub fn get<K: DataKind<'a>>(self) -> Option<K::Output> {
        K::get(self)
    }
}

impl<'a, T: Sample> DataKind<'a> for Packed<T> {
    type Output = &'a [T];

    fn get(data: Data<'a>) -> Option<Self::Output> {
        T::packed_samples(data)
    }
}

impl<T: Sample> private::Sealed for Packed<T> {}

impl<'a, T: Sample> DataKind<'a> for Planar<T> {
    type Output = Planes<'a, T>;

    fn get(data: Data<'a>) -> Option<Self::Output> {
        T::planar_samples(data)
    }
}

impl<T: Sample> private::Sealed for Planar<T> {}

impl SampleData for u8 {
    fn packed_samples(data: Data<'_>) -> Option<&[Self]> {
        match data {
            Data::PackedU8(samples) => Some(samples),
            _ => None,
        }
    }

    fn planar_samples(data: Data<'_>) -> Option<Planes<'_, Self>> {
        match data {
            Data::PlanarU8(planes) => Some(planes),
            _ => None,
        }
    }
}

impl SampleData for i16 {
    fn packed_samples(data: Data<'_>) -> Option<&[Self]> {
        match data {
            Data::PackedI16(samples) => Some(samples),
            _ => None,
        }
    }

    fn planar_samples(data: Data<'_>) -> Option<Planes<'_, Self>> {
        match data {
            Data::PlanarI16(planes) => Some(planes),
            _ => None,
        }
    }
}

impl SampleData for i32 {
    fn packed_samples(data: Data<'_>) -> Option<&[Self]> {
        match data {
            Data::PackedI32(samples) => Some(samples),
            _ => None,
        }
    }

    fn planar_samples(data: Data<'_>) -> Option<Planes<'_, Self>> {
        match data {
            Data::PlanarI32(planes) => Some(planes),
            _ => None,
        }
    }
}

impl SampleData for i64 {
    fn packed_samples(data: Data<'_>) -> Option<&[Self]> {
        match data {
            Data::PackedI64(samples) => Some(samples),
            _ => None,
        }
    }

    fn planar_samples(data: Data<'_>) -> Option<Planes<'_, Self>> {
        match data {
            Data::PlanarI64(planes) => Some(planes),
            _ => None,
        }
    }
}

impl SampleData for f32 {
    fn packed_samples(data: Data<'_>) -> Option<&[Self]> {
        match data {
            Data::PackedF32(samples) => Some(samples),
            _ => None,
        }
    }

    fn planar_samples(data: Data<'_>) -> Option<Planes<'_, Self>> {
        match data {
            Data::PlanarF32(planes) => Some(planes),
            _ => None,
        }
    }
}

impl SampleData for f64 {
    fn packed_samples(data: Data<'_>) -> Option<&[Self]> {
        match data {
            Data::PackedF64(samples) => Some(samples),
            _ => None,
        }
    }

    fn planar_samples(data: Data<'_>) -> Option<Planes<'_, Self>> {
        match data {
            Data::PlanarF64(planes) => Some(planes),
            _ => None,
        }
    }
}

impl<'a, T: Sample> Planes<'a, T> {
    pub fn len(&self) -> usize {
        self.pointers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pointers.is_empty()
    }

    pub fn plane(&self, index: usize) -> Option<&'a [T]> {
        let ptr = self.pointers.get(index)?.cast::<T>();
        Some(unsafe { slice::from_raw_parts(ptr, self.samples) })
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &'a [T]> {
        (*self).into_iter()
    }

    fn new(pointers: &'a [*mut u8], samples: usize) -> Option<Self> {
        pointers
            .iter()
            .all(|p| p.cast::<T>().is_aligned())
            .then_some(Self {
                pointers,
                samples,
                sample: PhantomData,
            })
    }
}

impl<'a, T: Sample> IntoIterator for Planes<'a, T> {
    type Item = &'a [T];
    type IntoIter = PlanesIter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        PlanesIter(self)
    }
}

impl<'a, T: Sample> Iterator for PlanesIter<'a, T> {
    type Item = &'a [T];

    fn next(&mut self) -> Option<Self::Item> {
        let plane = self.0.plane(0)?;
        self.0.pointers = &self.0.pointers[1..];
        Some(plane)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.0.len();
        (len, Some(len))
    }
}

impl<T: Sample> ExactSizeIterator for PlanesIter<'_, T> {}

mod private {
    use super::{Data, Planes, Sample};

    pub trait Sealed {}

    pub trait SampleData: Sized {
        fn packed_samples(data: Data<'_>) -> Option<&[Self]>;
        fn planar_samples(data: Data<'_>) -> Option<Planes<'_, Self>>
        where
            Self: Sample;
    }
}
